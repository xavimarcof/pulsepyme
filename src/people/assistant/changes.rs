//! Órdenes que cambian algo. Ninguna se aplica aquí: se deja una solicitud preparada, con lo
//! que cambiaría, para que la persona la apruebe.
use super::words::*;
use super::*;

type Step = Vec<(String, String)>;

fn pair(k: &str, v: impl Into<String>) -> (String, String) {
    (k.to_owned(), v.into())
}
/// Prepara una solicitud y redacta la respuesta con lo que cambiaría.
fn propose(ask: &Ask, title: &str, intro: &str, steps: Vec<Step>, notes: &[String]) -> Reply {
    match org::propose(ask.db, ask.g, Origin::Ai, title, steps) {
        Ok((id, detail)) => {
            let mut text = format!("{intro}\n\nQué cambiaría:");
            for d in &detail {
                text += &format!("\n· {d}")
            }
            for n in notes {
                text += &format!("\n{n}")
            }
            text += "\n\nTodavía no se ha aplicado nada. Revisa la propuesta de abajo y apruébala o recházala.";
            Reply { text, request: id }
        }
        Err(e) => {
            let reason = e.text();
            org::record(
                ask.db,
                &ask.g.login,
                Origin::Ai,
                org::Draft::new(Action::RequestCreate, title).result(format!("denegado: {reason}")),
            );
            say(format!("No puedo preparar ese cambio. {reason}"))
        }
    }
}

// ── Alta ──

const ONLY_THEIRS: [&str; 8] = [
    "unicamente a sus",
    "solo a sus",
    "solo sus",
    "unicamente sus",
    "solamente a sus",
    "solamente sus",
    "solo los suyos",
    "sus propios",
];
/// «Con acceso únicamente a sus clientes»: limita a registros propios lo que el rol dé más
/// amplio. Devuelve los ajustes.
fn narrowed(org: &Org, role: &str) -> Step {
    let cells = org.role_cells(role);
    let mut out = vec![];
    for m in [
        M::Leads,
        M::Contactos,
        M::Oportunidades,
        M::Seguimientos,
        M::Presupuestos,
        M::Contratos,
        M::Proyectos,
    ] {
        for (a, _) in m.info().acts {
            if cells.get(m, *a) > perms::OWN {
                out.push(pair(
                    &format!("p.{}.{}", m.key(), a.key()),
                    perms::OWN.to_string(),
                ))
            }
        }
    }
    out
}
pub(super) fn hire(ask: &Ask) -> Reply {
    let Some((_, role)) = ask.role else {
        return say(
            "¿Con qué perfil? Dime el rol, por ejemplo: «Crea un comercial llamado Carlos Ruiz con correo carlos@empresa.es». Los roles disponibles están en Equipo y permisos → Roles.",
        );
    };
    let name = proper_name(
        ask.text,
        &[
            "llamado",
            "llamada",
            "que se llama",
            "de nombre",
            "para",
            "invita a",
            "a",
        ],
    );
    let (Some(name), Some(login)) = (name, email_in(ask.text)) else {
        return say(format!(
            "Para preparar el alta como {} necesito el nombre y el correo con el que va a entrar esa persona. Escríbelo así: «Crea un {} llamado Carlos Ruiz con correo carlos@empresa.es». Recibirá un enlace de un solo uso para elegir su contraseña y vincular su aplicación.",
            role.name,
            role.name.to_lowercase()
        ));
    };
    let (first, last) = name.split_once(' ').unwrap_or((&name, ""));
    let mut fields = vec![
        Op::Create.field(),
        pair("nombre", first),
        pair("apellidos", last),
        pair("login", login.clone()),
        pair("rol", role.id.clone()),
        pair("modo", "invitar"),
    ];
    let mut notes = vec![];
    if ask.says(&ONLY_THEIRS) {
        let limits = narrowed(ask.org, &role.id);
        notes.push(if limits.is_empty() {
            format!("El rol {} ya limita el trabajo comercial a sus propios registros: no hace falta ningún ajuste.", role.name)
        } else {
            format!("He limitado a «solo registros propios» {} que el rol {} da sobre más registros.", import::wizard::plural(limits.len(), "permiso", "permisos"), role.name)
        });
        fields.extend(limits);
    }
    let draft = User {
        role: role.id.clone(),
        custom: Fields(fields.clone()).cells(true),
        ..Default::default()
    };
    let (cells, hidden) = ask.org.effective(&draft);
    notes.push("\nQué podrá hacer:".into());
    for line in summary(&cells, hidden) {
        notes.push(format!("· {line}"))
    }
    propose(
        ask,
        &format!("Alta de {name} como {}", role.name),
        &format!(
            "He preparado el alta de {name} ({login}) con el rol {}. Entrará con un enlace de invitación de un solo uso.",
            role.name
        ),
        vec![fields],
        &notes,
    )
}

// ── Suspender, reactivar o archivar, con reasignación opcional ──

/// Una orden de cambio de estado: la operación, sus verbos y cómo se cuenta.
pub(super) struct Turn {
    op: Op,
    verbs: &'static [&'static str],
    what: &'static str,
    note: &'static str,
}
const TURNS: [Turn; 3] = [
    Turn {
        op: Op::Suspend,
        verbs: &[
            "suspende",
            "suspender",
            "suspendela",
            "suspendelo",
            "bloquea",
            "bloquear",
            "desactiva",
            "desactivar",
        ],
        what: "la suspensión",
        note: "Al suspender se cierran sus sesiones, se desvincula su doble factor y se revocan sus conectores y dispositivos. Su historial y sus registros se conservan.",
    },
    Turn {
        op: Op::Reactivate,
        verbs: &["reactiva", "reactivar", "vuelve a activar", "reactivala"],
        what: "la reactivación",
        note: "Volverá a entrar con un enlace nuevo de un solo uso.",
    },
    Turn {
        op: Op::Archive,
        verbs: &[
            "archiva",
            "archivar",
            "archivala",
            "archivalo",
            "da de baja",
            "dar de baja",
        ],
        what: "el archivado",
        note: "Dejará de aparecer en las listas. Su historial y sus registros se conservan.",
    },
];
pub(super) fn turn(w: &[String]) -> Option<&'static Turn> {
    TURNS.iter().find(|t| has(w, t.verbs))
}
const KINDS: [(Records, &[&str]); 4] = [
    (Records::Clients, &["clientes", "contactos", "cartera"]),
    (Records::Leads, &["leads"]),
    (Records::Deals, &["oportunidades"]),
    (Records::Projects, &["proyectos"]),
];
/// Qué registros se piden reasignar: los que nombra o, si no nombra ninguno, todos.
fn kinds(ask: &Ask) -> Vec<Records> {
    let named: Vec<_> = KINDS
        .iter()
        .filter(|(_, keys)| ask.says(keys))
        .map(|(kind, _)| *kind)
        .collect();
    if named.is_empty() || ask.says(&["todo", "todos sus registros", "sus registros"]) {
        KINDS.iter().map(|(kind, _)| *kind).collect()
    } else {
        named
    }
}
pub(super) fn change_status(ask: &Ask, turn: &Turn) -> Reply {
    let Some(target) = object(&ask.w, turn.verbs, &ask.named) else {
        return say(
            "¿A quién? Dime el nombre de la persona tal como aparece en Equipo y permisos.",
        );
    };
    let mut steps = vec![];
    let mut intro = format!("He preparado {} de {}.", turn.what, target.full());
    if ask.says(&["reasigna", "reasignar", "pasa", "pasale", "traspasa"]) {
        let Some((_, dest)) = ask.named.iter().find(|(_, u)| u.id != target.id) else {
            return say(format!(
                "¿A quién paso los registros de {}? Dime el nombre de la persona que los recibe.",
                target.full()
            ));
        };
        let kinds = kinds(ask);
        let mut f = vec![
            Op::Reassign.field(),
            pair("id", target.id.to_string()),
            pair("destino", dest.id.to_string()),
        ];
        f.extend(kinds.iter().map(|k| pair("tipo", k.text())));
        steps.push(f);
        intro += &format!(
            " Antes se reasignan a {} sus {}.",
            dest.full(),
            Records::list(&kinds)
        );
    }
    steps.push(vec![
        turn.op.field(),
        pair("id", target.id.to_string()),
        pair("confirmar", "si"),
    ]);
    propose(
        ask,
        &format!("{} · {}", org::action_label(turn.op.text()), target.full()),
        &intro,
        steps,
        &[turn.note.to_owned()],
    )
}

// ── Rol y permisos de una persona ──

const CRITICAL: &str = "Es una operación crítica: al aprobarla tendrás que demostrar que eres tú, con un código de tu aplicación autenticadora o con tu contraseña.";

pub(super) fn change_role(ask: &Ask, role: &org::Role, target: &User) -> Reply {
    let old = ask.org.role_cells(&target.role);
    let new = ask.org.role_cells(&role.id);
    let notes = [
        format!(
            "Gana {} y pierde {} respecto a su rol actual ({}).",
            import::wizard::plural(old.missing(&new).len(), "permiso", "permisos"),
            new.missing(&old).len(),
            ask.org.role_name(&target.role)
        ),
        CRITICAL.to_owned(),
    ];
    propose(
        ask,
        &format!("Cambio de rol de {} a {}", target.full(), role.name),
        &format!(
            "He preparado el cambio de rol de {} a {}.",
            target.full(),
            role.name
        ),
        vec![vec![
            Op::Role.field(),
            pair("id", target.id.to_string()),
            pair("rol", role.id.clone()),
        ]],
        &notes,
    )
}
/// Campos del ajuste personal de alguien, tal como los espera `Op::Permissions`.
fn custom_fields(u: &User) -> Step {
    let mut out = vec![];
    for (m, row) in &u.custom {
        for (a, scope) in row {
            out.push((format!("p.{m}.{a}"), scope.to_string()))
        }
    }
    for (field, hide) in &u.fields {
        out.push((
            format!("c.{field}"),
            if *hide { Mask::Hide } else { Mask::Show }
                .text()
                .to_owned(),
        ))
    }
    out
}
/// Alcance que se pide para un permiso: el que nombra la frase o, si no nombra ninguno, el
/// que la persona ya tiene para ver ese módulo.
fn scope_asked(ask: &Ask, m: M, now: u8) -> u8 {
    if !m.info().scoped || ask.says(&["toda la empresa", "todos los registros", "de todos"]) {
        perms::ALL
    } else if ask.says(&["su departamento"]) {
        perms::DEPT
    } else if ask.says(&["su equipo"]) {
        perms::TEAM
    } else if ask.says(&["propios", "sus registros", "los suyos"]) {
        perms::OWN
    } else {
        now.max(perms::OWN)
    }
}
/// Dar o quitar un permiso concreto, conservando el resto de sus ajustes.
pub(super) fn change_permission(ask: &Ask, deny: bool) -> Reply {
    let (Some((_, target)), Some(m)) = (ask.named.first(), module_in(&ask.w)) else {
        return say(
            "Dime a quién y sobre qué módulo. Por ejemplo: «Quita a Marta el acceso a la facturación» o «Permite a Marta exportar contactos».",
        );
    };
    let a = ask.action(m);
    let now = ask.org.effective(target).0.get(m, A::Ver);
    let scope = if deny {
        perms::NONE
    } else {
        scope_asked(ask, m, now)
    };
    let mut fields = custom_fields(target);
    let mut set = |a: A| {
        let key = format!("p.{}.{}", m.key(), a.key());
        fields.retain(|(k, _)| *k != key);
        fields.push(pair(&key, scope.to_string()));
    };
    set(a);
    // Para conceder una acción hace falta «Ver» en el módulo.
    if !deny && a != A::Ver && now == perms::NONE {
        set(A::Ver);
    }
    fields.push(Op::Permissions.field());
    fields.push(pair("id", target.id.to_string()));
    let what = format!("{} · {}", m.label(), a.label());
    let (title, verb, note) = if deny {
        (
            "Denegar",
            "quitar",
            "Es una denegación expresa: prevalece sobre lo que le dé su rol, ahora y si el rol cambia.".to_owned(),
        )
    } else {
        (
            "Conceder",
            "dar",
            format!("Alcance: {}.", perms::scope_label(scope).to_lowercase()),
        )
    };
    propose(
        ask,
        &format!("{title} «{what}» a {}", target.full()),
        &format!(
            "He preparado {verb} el permiso «{what}» a {}.",
            target.full()
        ),
        vec![fields],
        &[m.explain(a).to_owned(), note, CRITICAL.to_owned()],
    )
}
