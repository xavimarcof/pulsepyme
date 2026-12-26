//! Alta de una persona en cinco pasos. Los datos viajan de un paso al siguiente en el
//! formulario: hasta el último no se guarda nada.
use super::*;

const STEPS: [&str; 5] = [
    "Datos personales",
    "Perfil",
    "Equipo y responsable",
    "Personalizar permisos",
    "Resumen e invitación",
];
/// Los pasos por los que se pasa. En el nivel sencillo, los dos opcionales solo salen si se piden.
fn steps(now: usize) -> &'static [usize] {
    if nivel::simple() && !matches!(now, 3 | 4) {
        &[1, 2, 5]
    } else {
        &[1, 2, 3, 4, 5]
    }
}
/// Campos con los que se personalizan los permisos.
fn custom_field(key: &str) -> bool {
    ["o.", "ov.", "ow.", "oi.", "c."]
        .iter()
        .any(|p| key.starts_with(p))
}
/// Qué campos pregunta cada paso.
pub(super) fn step_fields(step: usize, key: &str) -> bool {
    match step {
        1 => matches!(
            key,
            "nombre" | "apellidos" | "login" | "correo" | "telefono" | "cargo" | "inicio"
        ),
        2 => key == "rol",
        3 => matches!(key, "departamento" | "responsable" | "equipo"),
        4 => custom_field(key),
        _ => matches!(key, "modo" | "enviar"),
    }
}
fn wizard_page(step: usize, f: &Fields, error: &str) -> Html<String> {
    let live = org::live();
    let org = &live.org;
    let mut s = progress(step);
    if !error.is_empty() {
        s += &format!(
            "<div class='note bad' role=alert>{}<div><p>{}</p></div></div>",
            ui::icon("circle-alert"),
            esc(error)
        );
    }
    s += &format!("<article><h2>{}</h2>", STEPS[step - 1]);
    s += &post("/usuarios/nuevo");
    for (k, v) in f.0.iter().filter(|(k, _)| {
        !step_fields(step, k) && !matches!(k.as_str(), "paso" | "crear" | "codigo")
    }) {
        s += &hidden(k, v)
    }
    let role = match (org.place(f.get("login")), f.get("rol")) {
        (org::Place::Partner(p), _) => &p.role,
        (_, "") => perms::SALES,
        (_, chosen) => chosen,
    };
    s += &match step {
        1 => identity(f),
        2 => match org.place(f.get("login")) {
            org::Place::Partner(p) => lent(org, p),
            _ => profile(org, role),
        },
        3 => place(org, f),
        4 => custom(org, f, role),
        _ => review(org, f, role),
    };
    s += &buttons(step);
    page(
        "",
        "Nuevo usuario",
        if steps(step).len() == 3 {
            "Quién es, qué puede hacer y su enlace para entrar. Menos de un minuto."
        } else {
            "Cinco pasos. Los pasos 3 y 4 son opcionales: un comercial se crea en menos de un minuto."
        },
        "",
        &s,
    )
}
fn progress(step: usize) -> String {
    let mut s = String::from("<ol class=wzp aria-label='Pasos del alta'>");
    for (i, n) in steps(step).iter().copied().enumerate() {
        s += &format!(
            "<li{}><b>{}</b><span>{}</span></li>",
            if n == step {
                " aria-current=step"
            } else if n < step {
                " class=done"
            } else {
                ""
            },
            if n < step {
                ui::icon("check")
            } else {
                (i + 1).to_string()
            },
            STEPS[n - 1]
        );
    }
    s + "</ol>"
}
fn buttons(step: usize) -> String {
    let mut s = String::from("<div class=acts>");
    let path = steps(step);
    let at = path.iter().position(|n| *n == step).unwrap_or(0);
    if let Some(before) = at.checked_sub(1).map(|i| path[i]) {
        s += &format!("<button name=paso value={before} formnovalidate>Atrás</button>")
    }
    if let Some(next) = path.get(at + 1) {
        s += &format!("<button class=primary name=paso value={next}>Continuar</button>");
        if path.len() == 3 {
            if step == 2 {
                s += "<button name=paso value=3>Elegir equipo y permisos</button>"
            }
        } else if (2..5).contains(&step) {
            s += "<button name=paso value=5>Ir al resumen</button>"
        }
    } else {
        s += "<button class=primary name=crear value=1>Crear usuario</button>"
    }
    s + &format!("<a class='btn ghost' href='{BASE}'>Cancelar</a></div></form></article>")
}

// ── Los pasos ──

/// Lo escrito en un campo, listo para pintarlo.
fn val(f: &Fields, key: &str) -> String {
    esc(f.get(key))
}
fn login_hint() -> String {
    let live = org::live();
    let mut s = String::from("Es su identidad en el CRM.");
    if org::private() {
        s += " Tiene que ser el mismo con el que entra en Tailscale."
    }
    match live.org.entry.domains.as_slice() {
        [] => {}
        list => {
            s += &format!(
                " Se admiten los de {} y los de las empresas de fuera.",
                esc(&list.join(", "))
            )
        }
    }
    s
}
fn identity(f: &Fields) -> String {
    let used = ["correo", "telefono", "cargo", "inicio"]
        .iter()
        .any(|k| !f.get(k).is_empty());
    let rest = format!(
        "<label>Correo de contacto<input type=email name=correo maxlength=254 value='{}' placeholder='Si es distinto'></label><label>Teléfono<input name=telefono maxlength=40 value='{}' inputmode=tel></label><label>Cargo<input name=cargo maxlength=80 value='{}' placeholder='Ej. Comercial de zona'></label><label>Fecha de inicio<input type=date name=inicio value='{}'></label>",
        val(f, "correo"),
        val(f, "telefono"),
        val(f, "cargo"),
        val(f, "inicio")
    );
    format!(
        "<label>Nombre<input name=nombre required maxlength=80 value='{}' autofocus autocomplete=off></label><label>Apellidos<input name=apellidos maxlength=120 value='{}' autocomplete=off></label><label class=wide>Correo con el que va a entrar<input type=email name=login required maxlength=254 value='{}' autocomplete=off placeholder='nombre@empresa.es'><small>{}</small></label>{}",
        val(f, "nombre"),
        val(f, "apellidos"),
        val(f, "login"),
        login_hint(),
        ui::more(&rest, used)
    )
}
fn profile(org: &Org, role: &str) -> String {
    let g = team::grant().unwrap_or_default();
    let mut s = String::from(
        "<fieldset class=wide><legend>Elige el perfil de trabajo</legend><div class=rolepick>",
    );
    for r in org
        .roles
        .iter()
        .filter(|r| !r.archived && (g.owner || r.id != perms::OWNER))
        .filter(|r| org.entry.partners.iter().all(|p| p.role != r.id))
    {
        s += &format!(
            "<label><input type=radio name=rol value='{}'{} required><span><b>{}</b><small>{}</small><details><summary>Qué puede hacer</summary><ul>{}</ul></details></span></label>",
            esc(&r.id),
            if r.id == role { " checked" } else { "" },
            esc(&r.name),
            esc(&r.description),
            abilities(&org.role_cells(&r.id), org.role_hidden(&r.id))
        );
    }
    s + "</div></fieldset>"
}
/// Quien viene de una empresa de fuera no elige perfil: entra a lo que se le ha abierto a esa empresa.
fn lent(org: &Org, p: &org::Partner) -> String {
    format!(
        "<div class=wide><p>Su correo es de <b>{}</b>, una empresa de fuera. Entrará solo a lo que le has abierto:</p><ul>{}</ul><small>Se cambia en <a href='{BASE}/dominios'>Quién puede entrar</a>.</small></div>{}",
        esc(&p.name),
        abilities(
            &org::lent(&org.role_cells(&p.role)),
            org.role_hidden(&p.role)
        ),
        hidden("rol", &p.role)
    )
}
fn place(org: &Org, f: &Fields) -> String {
    format!(
        "<label>Departamento<select name=departamento>{}</select></label><label>Responsable directo<select name=responsable>{}</select></label>{}<small>Es opcional. Sirve para los permisos de «su equipo» y «su departamento».</small>",
        group_options(org, Kind::Dept, f.id("departamento"), 0, "Sin departamento"),
        people_options(org, f.id("responsable"), 0, "Sin responsable"),
        team_boxes(org, 0, &f.ids("equipo")),
    )
}
/// La persona tal como quedaría con el perfil y los ajustes elegidos.
fn draft(org: &Org, f: &Fields, role: &str) -> User {
    let mut u = User {
        role: role.to_owned(),
        ..Default::default()
    };
    apply_custom(&mut u, org, f);
    u
}
/// Aplica al borrador los ajustes personales que viajan en el formulario.
fn apply_custom(u: &mut User, org: &Org, f: &Fields) {
    let role = org.role_cells(&u.role);
    let pairs = Fields(matrix::read_custom(f, &role, &org::Custom::new()).0);
    u.custom = pairs.cells(true);
    for field in perms::FIELDS {
        match pairs.mask(*field) {
            Mask::Hide => {
                u.fields.insert(field.key().into(), true);
            }
            Mask::Show => {
                u.fields.insert(field.key().into(), false);
            }
            Mask::Unknown => {}
        }
    }
}
fn custom(org: &Org, f: &Fields, role: &str) -> String {
    format!(
        "<div class=wide><p>Este paso es opcional. Si el perfil «{}» encaja, continúa sin tocar nada.</p>{}</div>",
        esc(&org.role_name(role)),
        grid::custom_editor(org, &draft(org, f, role), Some(f))
    )
}
fn review(org: &Org, f: &Fields, role: &str) -> String {
    let draft = draft(org, f, role);
    let (cells, hidden) = org.effective(&draft);
    let custom: usize = draft.custom.values().map(BTreeMap::len).sum();
    let teams: Vec<String> = f
        .ids("equipo")
        .iter()
        .filter_map(|id| org.group(*id).map(|t| t.name.clone()))
        .collect();
    let direct = f.get("modo") == "activar" && org::private();
    let check = |on: bool| if on { " checked" } else { "" };
    format!(
        "<dl class='kv wide'><dt>Persona<dd>{} {}<dt>Entra con<dd>{}<dt>Cargo<dd>{}<dt>Perfil<dd>{}{}<dt>Departamento<dd>{}<dt>Responsable<dd>{}<dt>Equipos<dd>{}</dl><div class=wide><h3>Qué podrá hacer</h3><ul>{}</ul></div><fieldset class='wide modo'><legend>Cómo entra por primera vez</legend><label><input type=radio name=modo value=invitar{}> <span><b>Invitar con un enlace de un solo uso</b><small>{}Con él elige su contraseña y vincula su aplicación autenticadora. Caduca en 7 días y se puede revocar.</small></span></label>{}{}</fieldset>",
        val(f, "nombre"),
        val(f, "apellidos"),
        val(f, "login"),
        if f.get("cargo").is_empty() {
            "—".into()
        } else {
            val(f, "cargo")
        },
        esc(&org.role_name(role)),
        if custom > 0 {
            format!(
                " · {}",
                import::wizard::plural(custom, "ajuste personal", "ajustes personales")
            )
        } else {
            String::new()
        },
        org.group(f.id("departamento"))
            .map_or("—".into(), |d| esc(&d.name)),
        org.user(f.id("responsable"))
            .map_or("—".into(), |u| esc(&u.full())),
        if teams.is_empty() {
            "—".into()
        } else {
            esc(&teams.join(", "))
        },
        abilities(&cells, hidden),
        check(!direct),
        if org::private() { "Recomendado. " } else { "" },
        // Sin la red privada delante, nada dice quién es quien llega: hace falta el enlace.
        if org::private() {
            format!(
                "<label><input type=radio name=modo value=activar{}> <span><b>Activar directamente</b><small>Sin enlace: la primera vez que entre con su cuenta de Tailscale elegirá su contraseña y vinculará su aplicación.</small></span></label>",
                check(direct)
            )
        } else {
            String::new()
        },
        if mail::house().is_some() {
            "<label><input type=checkbox name=enviar value=si> Enviarle además el enlace por correo desde el buzón de la empresa</label>"
        } else {
            "<small>La empresa aún no tiene ningún buzón conectado desde el que enviar: al crear el usuario verás el enlace para copiarlo y mandárselo.</small>"
        }
    )
}

// ── Peticiones ──

pub async fn wizard() -> Page {
    team::need(M::Usuarios, A::Crear)?;
    Ok(wizard_page(1, &Fields::default(), ""))
}
pub async fn wizard_step(
    State(db): State<Db>,
    Extension(access): Extension<Arc<auth::Access>>,
    headers: HeaderMap,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    if !team::can(M::Usuarios, A::Crear) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let f = Fields(pairs);
    let live = org::live();
    // Comprobaciones tempranas, para no descubrir el error en el último paso.
    let problem = if f.get("nombre").is_empty() {
        "Escribe el nombre."
    } else if !org::valid_login(f.get("login")) {
        "Indica el correo con el que va a entrar, completo."
    } else if live
        .org
        .users
        .iter()
        .any(|u| u.login.eq_ignore_ascii_case(f.get("login")))
    {
        "Ya existe una persona con esa identidad. Si está archivada, reactívala desde la lista."
    } else if live.org.place(f.get("login")) == org::Place::Outside {
        "Ese dominio no se admite. Añádelo antes en «Quién puede entrar» o, si es de otra empresa, dale acceso allí."
    } else {
        ""
    };
    if !problem.is_empty() {
        return wizard_page(1, &f, problem).into_response();
    }
    if !f.has("crear") {
        let step = f.get("paso").parse::<usize>().unwrap_or(1).clamp(1, 5);
        let house = live.org.place(f.get("login")) == org::Place::House;
        if step > 2 && f.get("rol").is_empty() && house {
            return wizard_page(2, &f, "Elige un perfil para continuar.").into_response();
        }
        return wizard_page(step, &f, "").into_response();
    }
    let role = match live.org.place(f.get("login")) {
        org::Place::Partner(p) => live.org.role_cells(&p.role),
        _ => live.org.role_cells(f.get("rol")),
    };
    let mut fields: Vec<(String, String)> = f
        .0
        .iter()
        .filter(|(k, _)| !custom_field(k) && !matches!(k.as_str(), "paso" | "crear" | "op" | "id"))
        .cloned()
        .collect();
    fields.push(Op::Create.field());
    let (custom, lost) = matrix::read_custom(&f, &role, &org::Custom::new());
    fields.extend(custom.into_iter().filter(|(_, v)| !v.is_empty()));
    fields.push(note(lost));
    run(
        &db,
        &access,
        &headers,
        &format!("{BASE}/usuarios"),
        Fields(fields),
    )
    .await
}
