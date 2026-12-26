//! Roles: los perfiles de la empresa y la matriz de permisos de cada uno.
use super::*;

/// Propietario y Administrador no se modifican.
fn locked(r: &org::Role) -> bool {
    r.id == perms::OWNER || r.id == perms::ADMIN
}
fn duplicate_form(r: &org::Role) -> String {
    format!(
        "{}{}{}</form>",
        post("/roles"),
        hidden("id", &r.id),
        button(Op::RoleCopy, "sm", "Duplicar")
    )
}
pub async fn roles(Query(show): Query<Show>) -> Page {
    team::need(M::Roles, A::Ver)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let tabs = views(
        "Vista",
        "/roles",
        ["Perfiles", "Matriz completa"],
        "matriz",
        &show,
    );
    if show.ver == "matriz" {
        let body = tabs
            + "<p class=muted>Cada columna es un rol y cada fila un módulo. La etiqueta indica sobre qué registros actúa y debajo aparecen las acciones permitidas.</p>"
            + &grid::overview(org);
        return Ok(page(
            "/roles",
            "Roles y permisos",
            "Qué puede hacer cada perfil, módulo a módulo.",
            "",
            &body,
        ));
    }
    let mut body = tabs + "<div class=rolegrid>";
    for r in org.roles.iter().filter(|r| !r.archived) {
        body += &role_card(org, &g, r)
    }
    body += "</div>";
    if g.can(M::Roles, A::Crear) {
        body += &create_form(org)
    }
    body += &archived(org, &g);
    Ok(page(
        "/roles",
        "Roles y permisos",
        "Los perfiles predefinidos son plantillas: duplícalos o ajústalos a tu empresa. Propietario y Administrador están protegidos.",
        "",
        &body,
    ))
}
/// Un perfil de la lista, con lo que se puede hacer con él.
fn role_card(org: &Org, g: &Grant, r: &org::Role) -> String {
    let users = org
        .users
        .iter()
        .filter(|u| u.role == r.id && u.status != Status::Archived)
        .count();
    let locked = locked(r);
    format!(
        "<article><div class=cardhead><h2>{}</h2>{}</div><p>{}</p><small>{} · {}</small><div class=acts><a class='btn sm' href='{BASE}/roles/{}'>{}</a>{}{}</div></article>",
        esc(&r.name),
        if locked {
            ui::badge("info", "Protegido")
        } else if r.system {
            ui::badge("", "Predefinido")
        } else {
            ui::badge("ai", "Personalizado")
        },
        esc(&r.description),
        match users {
            0 => "Nadie lo tiene".to_owned(),
            n => import::wizard::plural(n, "persona", "personas"),
        },
        esc(&r.home),
        esc(&r.id),
        if locked || !g.can(M::Roles, A::Editar) {
            "Ver permisos"
        } else {
            "Ver y editar"
        },
        if g.can(M::Roles, A::Crear) {
            duplicate_form(r)
        } else {
            String::new()
        },
        if r.id != perms::OWNER {
            format!(
                "<form method=post action='/crm/vista-previa'><button class=sm name=ver value='r.{}' title='Ver el CRM con este perfil, sin poder cambiar nada'>Ver como</button></form>",
                esc(&r.id)
            )
        } else {
            String::new()
        }
    )
}
fn create_form(org: &Org) -> String {
    format!(
        "<article><h2>{}Crear un rol personalizado</h2><p>Parte de un perfil existente y ajusta después su matriz. Nunca podrá conceder más permisos de los que tú tienes.</p>{}<label>Nombre<input name=nombre required maxlength=60 placeholder='Ej. Comercial sénior'></label><label>Partir de<select name=base>{}</select></label><label class=wide>Descripción<input name=descripcion maxlength=300></label>{}</form></article>",
        ui::icon("plus"),
        post("/roles"),
        org.roles
            .iter()
            .filter(|r| !r.archived)
            .map(|r| option(&r.id, &r.name, r.id == perms::CUSTOM))
            .collect::<String>(),
        button(Op::RoleCreate, "primary", "Crear rol")
    )
}
fn archived(org: &Org, g: &Grant) -> String {
    let archived: Vec<_> = org.roles.iter().filter(|r| r.archived).collect();
    if archived.is_empty() {
        return String::new();
    }
    let mut s = String::from("<article><h2>Roles archivados</h2>");
    for r in archived {
        s += &format!(
            "<div class=row><div><b>{}</b><small>{}</small></div>{}</div>",
            esc(&r.name),
            esc(&r.description),
            if g.can(M::Roles, A::Restaurar) {
                format!(
                    "{}{}{}</form>",
                    post("/roles"),
                    hidden("id", &r.id),
                    button(Op::RoleRestore, "sm", "Recuperar")
                )
            } else {
                String::new()
            }
        )
    }
    s + "</article>"
}

// ── Un rol ──

/// Matriz de un rol. `draft` trae los cambios que aún no se han guardado: el formulario, los
/// permisos y los campos ocultos.
fn role_page(id: &str, draft: Option<(&Fields, Cells, u8)>, note: &str) -> Page {
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let r = org.role(id).ok_or(StatusCode::NOT_FOUND)?;
    let editable =
        !locked(r) && g.can(M::Roles, A::Editar) && (g.owner || g.role != r.id) && !team::preview();
    let (cells, hid, name, description) = match &draft {
        Some((f, c, h)) => (
            c.clone(),
            *h,
            f.get("nombre").to_owned(),
            f.get("descripcion").to_owned(),
        ),
        None => (
            org.role_cells(id),
            org.role_hidden(id),
            r.name.clone(),
            r.description.clone(),
        ),
    };
    let mut body = ui::back(&format!("{BASE}/roles"), "Roles");
    if !note.is_empty() {
        body += &format!(
            "<div class='note warn' role=status>{}<div><p>{}</p></div></div>",
            ui::icon("triangle-alert"),
            esc(note)
        );
    }
    if draft.is_none() {
        body += &grid::trimmed_note(&org.role_trimmed(id))
    }
    body += &explain(&g, r, editable);
    body += &if editable {
        format!(
            "<article><form method=post action='{BASE}/roles/{}' class=wideform><label>Nombre del rol<input name=nombre required maxlength=60 value='{}'></label><label class=wide>Descripción<input name=descripcion maxlength=300 value='{}'></label><div class=wide>{}</div><div class='acts wide'><button class=primary name=guardar value=1>Guardar rol</button><small>El cambio se aplica al instante a todas las personas con este rol.</small></div></form></article>",
            esc(&r.id),
            esc(&name),
            esc(&description),
            grid::editor(&cells, hid)
        )
    } else {
        format!(
            "<article><p>{}</p>{}</article>",
            esc(&description),
            grid::plain(&cells, hid)
        )
    };
    body += "<div class=cols>";
    body += &holders(org, r);
    body += &actions(&g, r, editable);
    body += "</div>";
    Ok(page(
        "/roles",
        &esc(&name),
        "Matriz de permisos por módulo y acción.",
        "",
        &body,
    ))
}
/// Por qué no se puede modificar este rol.
fn explain(g: &Grant, r: &org::Role, editable: bool) -> String {
    if editable {
        return String::new();
    }
    if locked(r) {
        return format!(
            "<div class=note>{}<div><p>{}</p></div></div>",
            ui::icon("lock"),
            if r.id == perms::OWNER {
                "El propietario tiene control total y este rol no se puede modificar. Siempre queda al menos un propietario activo."
            } else {
                "El administrador gestiona usuarios, roles, equipos y la configuración. No puede tocar la cuenta de un propietario, nombrarse propietario ni conceder más de lo que tiene. Si necesitas un administrador con menos alcance, duplica este rol y recórtalo."
            }
        );
    }
    format!(
        "<div class=note>{}<div><p>Puedes consultar este rol, pero no modificarlo{}.</p></div></div>",
        ui::icon("info"),
        if g.role == r.id {
            ": nadie cambia los permisos de su propio rol"
        } else {
            ""
        }
    )
}
/// Las personas que lo tienen.
fn holders(org: &Org, r: &org::Role) -> String {
    let users: Vec<&User> = org
        .users
        .iter()
        .filter(|u| u.role == r.id && u.status != Status::Archived)
        .collect();
    let mut s = format!("<article><h2>Personas con este rol · {}</h2>", users.len());
    if users.is_empty() {
        s += "<p class=muted>Nadie lo tiene asignado.</p>"
    }
    for u in users.iter().take(12) {
        s += &person_row(u, &u.title, &status_badge(u.status))
    }
    s + "</article>"
}
fn actions(g: &Grant, r: &org::Role, editable: bool) -> String {
    let mut s = String::from("<article><h2>Acciones</h2>");
    if r.id != perms::OWNER {
        s += &format!(
            "<form method=post action='/crm/vista-previa'><button name=ver value='r.{}'>{}Ver el CRM con este perfil</button></form>",
            esc(&r.id),
            ui::icon("eye")
        );
    }
    if g.can(M::Roles, A::Crear) {
        s += &format!(
            "{}{}<label>Nombre de la copia<input name=nombre maxlength=60 placeholder='Copia de {}'></label>{}</form>",
            post("/roles"),
            hidden("id", &r.id),
            esc(&r.name),
            button(Op::RoleCopy, "", "Duplicar")
        );
    }
    if editable && r.system {
        s += &format!(
            "<details><summary>Restablecer valores de fábrica</summary>{}{}<label><input type=checkbox required> Volver a la plantilla original de este perfil</label>{}</form></details>",
            post("/roles"),
            hidden("id", &r.id),
            button(Op::RoleFactory, "", "Restablecer")
        );
    }
    if !locked(r) && g.can(M::Roles, A::Archivar) {
        s += &format!(
            "<details><summary>Archivar este rol</summary><p>Solo se puede archivar si nadie lo tiene. Deja de ofrecerse al crear usuarios.</p>{}{}<label><input type=checkbox required> Confirmo el archivado</label>{}</form></details>",
            post("/roles"),
            hidden("id", &r.id),
            button(Op::RoleArchive, "danger", "Archivar")
        );
    }
    s + "</article>"
}
pub async fn role(Path(id): Path<String>) -> Page {
    team::need(M::Roles, A::Ver)?;
    role_page(&id, None, "")
}
pub async fn role_save(
    State(db): State<Db>,
    Extension(access): Extension<Arc<auth::Access>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    if !team::can(M::Roles, A::Editar) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let f = Fields(pairs);
    let path = format!("{BASE}/roles/{id}");
    // Vuelta de la verificación: los campos ya están convertidos.
    if f.has("convertido") {
        return run(&db, &access, &headers, &path, f).await;
    }
    let hid = perms::FIELDS
        .iter()
        .filter(|x| f.mask(**x) == Mask::Hide)
        .fold(0, |acc, x| acc | x.bit());
    let cells = matrix::read(&f, &org::live().org.role_cells(&id));
    if f.has("grupo") && !f.has("guardar") {
        return match role_page(
            &id,
            Some((&f, cells, hid)),
            "Cambios sin guardar. Revisa la matriz y pulsa «Guardar rol».",
        ) {
            Ok(html) => html.into_response(),
            Err(code) => code.into_response(),
        };
    }
    let (done, added) = matrix::complete(&f, &cells);
    let mut fields = vec![
        Op::RoleSave.field(),
        ("id".to_owned(), id.clone()),
        ("nombre".to_owned(), f.get("nombre").to_owned()),
        ("descripcion".to_owned(), f.get("descripcion").to_owned()),
        ("codigo".to_owned(), f.get("codigo").to_owned()),
        ("convertido".to_owned(), "1".to_owned()),
    ];
    // Lo que las dependencias quiten después lo dice la operación al guardar.
    fields.extend(matrix::fields(&done));
    for x in perms::FIELDS {
        if hid & x.bit() != 0 {
            fields.push((format!("c.{}", x.key()), Mask::Hide.text().into()))
        }
    }
    if !added.is_empty() {
        let names = |a: A| {
            let list: Vec<&str> = (added.iter().filter(|x| x.1 == a))
                .map(|(m, _)| m.label())
                .collect();
            (!list.is_empty()).then(|| format!("«{}» en {}", a.short(), list.join(", ")))
        };
        let names: Vec<String> = [A::Ver, A::Importes]
            .into_iter()
            .filter_map(names)
            .collect();
        let names = names.join(" y ");
        fields.push(note(format!(
            "Se ha añadido {names} porque otras casillas lo necesitaban."
        )));
    }
    run(&db, &access, &headers, &path, Fields(fields)).await
}
/// Lo que hay que añadir al aviso de una operación cuando se aplique. Viaja con sus campos, también al pedir
/// el código: si se abandona o se rechaza, se va con ella.
pub fn note(text: String) -> (String, String) {
    (NOTE.into(), text)
}
pub const NOTE: &str = "nota";
