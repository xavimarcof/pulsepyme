//! Equipos y departamentos: cómo se agrupan las personas.
use super::*;

/// Cifras de la empresa con las que se resume cada grupo.
struct Figures {
    /// Registros asignados a cada persona.
    load: BTreeMap<String, [usize; 4]>,
    /// Ventas aceptadas del mes por responsable, solo para quien ve los objetivos.
    sold: Option<BTreeMap<String, i64>>,
}
impl Figures {
    fn read(db: &Database, g: &Grant) -> Self {
        Figures {
            load: workload(db),
            sold: org::sees_goals(g).then(|| sold(db)),
        }
    }
}
pub async fn groups(State(db): State<Db>) -> Page {
    team::need(M::Equipos, A::Ver)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let figures = Figures::read(&db, &g);
    let mut body = String::new();
    for (kind, title, hint) in [
        (
            Kind::Dept,
            "Departamentos",
            "Cada persona pertenece a un único departamento.",
        ),
        (
            Kind::Team,
            "Equipos",
            "Una persona puede estar en varios equipos.",
        ),
    ] {
        body += &format!("<h2>{title}</h2><p class=muted>{hint}</p><div class=rolegrid>");
        let list: Vec<_> = org.groups.iter().filter(|x| x.kind == kind).collect();
        if list.is_empty() {
            body += &format!(
                "<article>{}</article>",
                ui::empty(
                    "users-round",
                    &format!("Aún no hay {}", title.to_lowercase()),
                    "Sirven para que un responsable vea los registros de su gente sin ver los del resto.",
                    ""
                )
            );
        }
        for x in list {
            body += &group_card(org, &g, &figures, x)
        }
        body += "</div>";
        if g.can(M::Equipos, A::Crear) {
            body += &format!(
                "<article><details><summary>{}Crear {}</summary>{}</details></article>",
                ui::icon("plus"),
                if kind == Kind::Dept {
                    "un departamento"
                } else {
                    "un equipo"
                },
                group_form(org, &g, None, kind)
            );
        }
    }
    Ok(page(
        "/grupos",
        "Equipos y departamentos",
        "Organiza a las personas. Los permisos «su equipo» y «su departamento» se apoyan en esto y en el responsable directo de cada persona.",
        "",
        &body,
    ))
}
fn group_card(org: &Org, g: &Grant, figures: &Figures, x: &org::Group) -> String {
    let members: Vec<&User> = x.members.iter().filter_map(|id| org.user(*id)).collect();
    let records: usize = members
        .iter()
        .map(|u| {
            figures
                .load
                .get(&u.login)
                .map_or(0, |l| l.iter().sum::<usize>())
        })
        .sum();
    let faces: String = members.iter().take(6).map(|u| face(u, false)).collect();
    format!(
        "<article class='tone {}'><div class=cardhead><h2><i class=dot></i>{}</h2>{}</div><p>{}</p><div class=faces>{faces}{}</div><small>Responsable: {} · {} · {}{}</small>{}</article>",
        esc(&x.color),
        esc(&x.name),
        if g.can(M::Equipos, A::Editar) {
            format!("<a class='btn sm' href='{BASE}/grupos/{}'>Editar</a>", x.id)
        } else {
            String::new()
        },
        esc(&x.description),
        if members.len() > 6 {
            format!("<small>+{}</small>", members.len() - 6)
        } else {
            String::new()
        },
        org.user(x.lead)
            .map_or("sin responsable".into(), |u| esc(&u.full())),
        import::wizard::plural(members.len(), "miembro", "miembros"),
        import::wizard::plural(records, "registro asignado", "registros asignados"),
        org.group(x.parent)
            .map_or(String::new(), |p| format!(" · depende de {}", esc(&p.name))),
        goal(figures, x, &members),
    )
}
/// Lo que se dice del objetivo a quien no ve los importes.
const UNSEEN: &str = "Tiene un objetivo mensual. No tienes permiso para ver importes.";
/// Cómo va el objetivo del mes del grupo.
fn goal(figures: &Figures, x: &org::Group, members: &[&User]) -> String {
    if x.goal <= 0 {
        return String::new();
    }
    let Some(sold) = &figures.sold else {
        return format!("<small>{UNSEEN}</small>");
    };
    let done: i64 = members
        .iter()
        .map(|u| sold.get(&u.login).copied().unwrap_or(0))
        .sum();
    format!(
        "<progress max={} value={} aria-label='Objetivo del mes'></progress><small>{} de {} aceptado este mes</small>",
        x.goal,
        done.clamp(0, x.goal),
        web::kept(web::money(done)),
        web::kept(web::money(x.goal))
    )
}

// ── Alta y edición ──

/// El campo del objetivo. A quien no ve los importes no se le ofrece, y al guardar se conserva.
fn goal_field(me: &Grant, goal: i64) -> String {
    if org::sees_goals(me) {
        format!(
            "<label>Objetivo mensual de ventas (€)<input name=objetivo inputmode=decimal placeholder='Opcional' value='{}'></label>",
            if goal > 0 {
                dashboard::facturas::decimal(goal)
            } else {
                String::new()
            }
        )
    } else if goal > 0 {
        format!("<small class=wide>{UNSEEN}</small>")
    } else {
        String::new()
    }
}
/// `me` es quien edita y `g`, el grupo, si ya existe.
fn group_form(org: &Org, me: &Grant, g: Option<&org::Group>, kind: Kind) -> String {
    let empty = org::Group::default();
    let cur = g.unwrap_or(&empty);
    let mut s = post("/grupos");
    if let Some(g) = g {
        s += &hidden("id", g.id);
    } else {
        s += &hidden("tipo", kind.key());
    }
    s += &hidden("miembros", 1);
    s += &format!(
        "<label>Nombre<input name=nombre required maxlength=60 value='{}'></label><label>Responsable<select name=responsable>{}</select></label><label class=wide>Descripción<input name=descripcion maxlength=300 value='{}'></label><label>Color<select name=color>{}</select></label><label>Depende de<select name=padre>{}</select></label>{}<fieldset class=wide><legend>Miembros</legend><div class='picklist all'>",
        esc(&cur.name),
        people_options(org, cur.lead, 0, "Sin responsable"),
        esc(&cur.description),
        org::colors()
            .iter()
            .map(|c| option(
                c,
                &c[..1]
                    .to_uppercase()
                    .chars()
                    .chain(c[1..].chars())
                    .collect::<String>(),
                cur.color == *c
            ))
            .collect::<String>(),
        group_options(org, kind, cur.parent, cur.id, "Ninguno"),
        goal_field(me, cur.goal)
    );
    for u in org.users.iter().filter(|u| u.status != Status::Archived) {
        s += &format!(
            "<label><input type=checkbox name=miembro value={}{}> {}</label>",
            u.id,
            if cur.members.contains(&u.id) {
                " checked"
            } else {
                ""
            },
            esc(&u.full())
        )
    }
    s + &format!(
        "</div></fieldset>{}</form>",
        if g.is_some() {
            button(Op::GroupSave, "primary", "Guardar")
        } else {
            button(Op::GroupCreate, "primary", "Crear")
        }
    )
}
pub async fn group(Path(id): Path<u64>) -> Page {
    team::need(M::Equipos, A::Editar)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let x = org.group(id).ok_or(StatusCode::NOT_FOUND)?;
    let mut body = ui::back(&format!("{BASE}/grupos"), "Equipos y departamentos");
    body += &format!(
        "<article><h2>{}</h2>{}</article>",
        esc(&x.name),
        group_form(org, &g, Some(x), x.kind)
    );
    if g.can(M::Equipos, A::Eliminar) {
        body += &format!(
            "<article><details><summary>Eliminar</summary><p>Las personas y sus registros no cambian: solo desaparece la agrupación.</p>{}{}<label><input type=checkbox required> Confirmo la eliminación</label>{}</form></details></article>",
            post("/grupos"),
            hidden("id", x.id),
            button(Op::GroupDelete, "danger", "Eliminar")
        );
    }
    Ok(page(
        "/grupos",
        if x.kind == Kind::Dept {
            "Departamento"
        } else {
            "Equipo"
        },
        "",
        "",
        &body,
    ))
}
