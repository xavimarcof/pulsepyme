//! El vocabulario del asistente: qué palabras nombran a una persona, un rol, un módulo o
//! una acción. Todo se compara sin tildes ni mayúsculas.
use super::*;

/// Palabras del texto, sin tildes ni signos, con su posición.
pub(super) fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| {
            !(c.is_alphanumeric() || c == '@' || c == '.' || c == '_' || c == '-' || c == '+')
        })
        .map(|w| w.trim_matches(|c| c == '.' || c == '-').to_owned())
        .filter(|w| !w.is_empty())
        .collect()
}
/// De cada palabra del texto, en el mismo orden que `words`: ella misma si va con mayúscula y pegada a la
/// anterior, sin una coma ni un punto en medio. Detrás de un nombre de pila, es un apellido.
fn surnames(text: &str) -> Vec<Option<String>> {
    let mut out = vec![];
    let mut joined = false;
    for raw in text.split_whitespace() {
        for (i, part) in raw
            .split(|c: char| {
                !(c.is_alphanumeric() || c == '@' || c == '.' || c == '_' || c == '-' || c == '+')
            })
            .enumerate()
        {
            joined &= i == 0;
            let clean = part.trim_matches(|c| c == '.' || c == '-');
            if clean.is_empty() {
                continue;
            }
            let capital = clean.chars().next().is_some_and(char::is_uppercase);
            out.push((joined && capital).then(|| fold(clean)));
            joined = true;
        }
        joined &= raw.ends_with(|c: char| c.is_alphanumeric());
    }
    out
}
/// Posición de una secuencia de palabras dentro de otra.
fn at(hay: &[String], needle: &str) -> Option<usize> {
    let n = words(needle);
    if n.is_empty() || n.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - n.len()).find(|i| hay[*i..*i + n.len()] == n[..])
}
pub(super) fn has(hay: &[String], needles: &[&str]) -> bool {
    needles.iter().any(|n| at(hay, n).is_some())
}
/// Personas nombradas en el texto, por orden de aparición. Se reconoce el nombre
/// completo, el nombre de pila o la identidad.
pub(super) fn mentions<'a>(
    org: &'a Org,
    w: &[String],
    original: &str,
) -> Result<Vec<(usize, &'a User)>, String> {
    let surnames = surnames(original);
    let mut hits: Vec<(usize, usize, &User)> = vec![];
    for u in org.users.iter().filter(|u| u.status != Status::Archived) {
        let mut keys = vec![u.full(), u.login.clone()];
        if !u.name.is_empty() {
            keys.push(u.name.clone())
        }
        if let Some(p) = keys
            .iter()
            .filter_map(|k| at(w, k).map(|p| (p, words(k).len())))
            .max_by_key(|(_, len)| *len)
            // «Marta Ferrer» no es Marta Sanz, aunque se llamen igual.
            .filter(|(p, len)| {
                *len >= words(&u.full()).len()
                    || match surnames.get(p + len) {
                        Some(Some(next)) if surnames.len() == w.len() => {
                            words(&u.surname).contains(next)
                                || role_in(org, std::slice::from_ref(next)).is_some()
                                || module_in(std::slice::from_ref(next)).is_some()
                        }
                        _ => true,
                    }
            })
        {
            hits.push((p.0, p.1, u))
        }
    }
    hits.sort_by_key(|h| (h.0, std::cmp::Reverse(h.1)));
    let mut out: Vec<(usize, &User)> = vec![];
    for (pos, len, u) in &hits {
        // Dos personas con el mismo nombre de pila en el mismo sitio: hay que precisar.
        if let Some((_, _, other)) = hits
            .iter()
            .find(|(p, l, o)| p == pos && l == len && o.id != u.id)
        {
            return Err(format!(
                "Hay más de una persona que encaja ({} y {}). Escribe el nombre completo o su correo.",
                u.full(),
                other.full()
            ));
        }
        if !out.iter().any(|(p, _)| p == pos) {
            out.push((*pos, u))
        }
    }
    Ok(out)
}
/// Variantes de un nombre de rol: «administradora», «directora comercial»…
fn role_forms(name: &str) -> Vec<String> {
    let base = fold(name);
    let mut out = vec![base.clone()];
    let first = base.split(' ').next().unwrap_or("").to_owned();
    let rest = base[first.len()..].to_owned();
    for (m, f) in [("or", "ora"), ("o", "a")] {
        if let Some(stem) = first.strip_suffix(m) {
            out.push(format!("{stem}{f}{rest}"));
            break;
        }
    }
    out
}
pub(super) fn role_in<'a>(org: &'a Org, w: &[String]) -> Option<(usize, &'a org::Role)> {
    org.roles
        .iter()
        .filter(|r| !r.archived)
        .filter_map(|r| {
            role_forms(&r.name)
                .iter()
                .filter_map(|f| at(w, f).map(|p| (p, words(f).len())))
                .max_by_key(|(_, len)| *len)
                .map(|(p, len)| (p, len, r))
        })
        .max_by_key(|(_, len, _)| *len)
        .map(|(p, _, r)| (p, r))
}
const MODULE_WORDS: &[(M, &[&str])] = &[
    (
        M::Rectificativas,
        &["facturas rectificativas", "rectificativas"],
    ),
    (M::Facturacion, &["facturacion", "facturas", "factura"]),
    (M::Cobros, &["cobros", "pagos"]),
    (M::Vencimientos, &["vencimientos"]),
    (M::Leads, &["leads"]),
    (M::Contactos, &["contactos", "clientes"]),
    (M::Oportunidades, &["oportunidades"]),
    (M::Seguimientos, &["seguimientos"]),
    (M::Presupuestos, &["presupuestos"]),
    (M::Contratos, &["contratos"]),
    (M::Catalogo, &["catalogo", "productos"]),
    (M::Tarifas, &["tarifas", "precios"]),
    (M::Proyectos, &["proyectos"]),
    (M::Tablero, &["tablero kanban", "kanban"]),
    (M::Calendario, &["calendario"]),
    (M::Gantt, &["gantt"]),
    (M::Tareas, &["tareas"]),
    (M::Documentos, &["documentos", "archivos"]),
    (M::Informes, &["informes", "informe", "estadisticas"]),
    (M::Agentes, &["agentes de ia", "agentes"]),
    (M::Asistente, &["asistente"]),
    (M::Buzon, &["buzon", "bandeja"]),
    (M::Whatsapp, &["whatsapp"]),
    (M::Correo, &["correo electronico", "correos", "correo"]),
    (
        M::Datos,
        &["importacion y exportacion", "importacion", "exportacion"],
    ),
    (M::Usuarios, &["usuarios"]),
    (M::Roles, &["roles"]),
    (
        M::Equipos,
        &["equipos y departamentos", "departamentos", "equipos"],
    ),
    (M::Seguridad, &["seguridad", "sesiones"]),
    (M::Auditoria, &["registro de actividad", "auditoria"]),
    (
        M::Empresa,
        &[
            "configuracion empresarial",
            "datos de la empresa",
            "configuracion",
        ],
    ),
    (M::Integraciones, &["integraciones"]),
    (M::Mcp, &["mcp", "conectores"]),
    (M::Automatizaciones, &["automatizaciones"]),
    (M::Copias, &["copias de seguridad", "copias"]),
    (M::Mando, &["centro de mando"]),
    (M::Agenda, &["agenda"]),
    (M::Revision, &["por revisar", "revision"]),
];
pub(super) fn module_in(w: &[String]) -> Option<M> {
    MODULE_WORDS
        .iter()
        .flat_map(|(m, keys)| keys.iter().map(move |k| (*m, *k)))
        .filter(|(_, k)| at(w, k).is_some())
        .max_by_key(|(_, k)| k.len())
        .map(|(m, _)| m)
}
const ACTION_WORDS: &[(A, &[&str])] = &[
    (A::Importes, &["importes", "importes economicos", "cifras"]),
    (A::Exportar, &["exportar", "exporte", "exportacion"]),
    (A::Importar, &["importar", "importe datos"]),
    (A::Descargar, &["descargar", "descargue"]),
    (A::Enviar, &["enviar", "envie", "mandar"]),
    (A::Aprobar, &["aprobar", "apruebe"]),
    (A::Asignar, &["asignar", "asigne", "reasignar"]),
    (A::Eliminar, &["eliminar", "borrar", "elimine", "borre"]),
    (A::Archivar, &["archivar", "archive"]),
    (A::Restaurar, &["restaurar", "restaure", "recuperar"]),
    (A::Configurar, &["configurar", "configure"]),
    (A::Ejecutar, &["ejecutar", "ejecute", "lanzar"]),
    (A::Crear, &["crear", "cree", "dar de alta"]),
    (
        A::Editar,
        &["editar", "edite", "modificar", "modifique", "cambiar"],
    ),
    (A::Informes, &["consultar informes"]),
    (
        A::Ver,
        &[
            "ver",
            "vea",
            "consultar",
            "consulte",
            "acceder",
            "acceso",
            "entrar",
        ],
    ),
];
pub(super) fn action_in(w: &[String]) -> Option<A> {
    ACTION_WORDS
        .iter()
        .find(|(_, keys)| has(w, keys))
        .map(|(a, _)| *a)
}
pub(super) fn number(w: &[String]) -> Option<i64> {
    w.iter()
        .find_map(|x| x.parse::<i64>().ok())
        .filter(|n| (1..=3650).contains(n))
}
/// Nombre propio escrito tras «llamado», «a»… tal como lo escribió la persona.
pub(super) fn proper_name(original: &str, after: &[&str]) -> Option<String> {
    let tokens: Vec<&str> = original.split_whitespace().collect();
    let folded: Vec<String> = tokens.iter().map(|t| fold(t)).collect();
    for key in after {
        let k = words(key);
        let Some(i) = (0..folded.len().saturating_sub(k.len() - 1)).find(|i| {
            k.iter().enumerate().all(|(j, part)| {
                folded[i + j].trim_matches(|c: char| !c.is_alphanumeric()) == *part
            })
        }) else {
            continue;
        };
        let mut name = vec![];
        for t in tokens.iter().skip(i + k.len()).take(4) {
            let clean = t.trim_matches(|c: char| !c.is_alphanumeric());
            let stop = clean.is_empty()
                || t.contains('@')
                || !clean.chars().next().is_some_and(char::is_uppercase);
            if stop {
                break;
            }
            name.push(clean.to_owned());
            if t.ends_with([',', '.', ';', ':']) {
                break;
            }
        }
        if !name.is_empty() {
            return Some(name.join(" "));
        }
    }
    None
}
pub(super) fn email_in(original: &str) -> Option<String> {
    original
        .split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| !(c.is_alphanumeric()))
                .to_lowercase()
        })
        .find(|t| org::valid_login(t))
}
/// ¿Habla el mensaje de usuarios, roles o permisos? Si no, sigue el asistente general.
pub(super) fn about_team(w: &[String]) -> bool {
    has(
        w,
        &[
            "usuario",
            "usuarios",
            "permiso",
            "permisos",
            "rol",
            "roles",
            "acceso a",
            "accesos",
            "suspendidos",
            "suspendidas",
            "invitaciones",
            "invitacion pendiente",
            "sesiones abiertas",
            "sesiones activas",
            "doble factor",
            "2fa",
            "autenticador",
            "sin entrar",
            "inactivos",
        ],
    )
}
/// ¿Habla de clientes, y no de quién del equipo puede qué? «¿Qué clientes están inactivos?» es para el
/// asistente general, aunque «inactivos» se diga también de las personas.
pub(super) fn about_clients(w: &[String]) -> bool {
    has(
        w,
        &[
            "cliente",
            "clientes",
            "contacto",
            "contactos",
            "lead",
            "leads",
            "ficha",
            "fichas",
            "presupuesto",
            "presupuestos",
            "factura",
            "pedido",
        ],
    ) && !has(
        w,
        &[
            "permiso",
            "permisos",
            "rol",
            "roles",
            "quien",
            "quienes",
            "que usuarios",
            "que personas",
            "que trabajadores",
            "que comerciales",
            "puede",
            "pueden",
            "doble factor",
            "2fa",
        ],
    )
}
/// ¿Pregunta cómo se hace o qué es algo del equipo, y no quién ni qué permisos? «Un usuario como
/// facturación» no pregunta nada: `role` es la posición del rol en la frase.
pub(super) fn how_to(w: &[String], role: Option<usize>) -> bool {
    let how = w.iter().enumerate().any(|(i, x)| {
        x == "como"
            && role != Some(i + 1)
            && !w
                .get(i + 1)
                .is_some_and(|n| ["un", "una", "el", "la"].contains(&n.as_str()))
    });
    let asks = how
        || has(
            w,
            &[
                "donde",
                "que es",
                "que son",
                "que significa",
                "que diferencia",
                "que pasa",
                "que hago",
                "para que sirve",
                "para que sirven",
                "por que",
                "se puede",
                "se pueden",
                "hay que",
            ],
        );
    asks && !has(
        w,
        &[
            "quien",
            "quienes",
            "cuantos",
            "cuantas",
            "que usuarios",
            "que personas",
            "que permisos",
            "que puede",
            "que pueden",
            "como estan",
        ],
    )
}
/// Persona sobre la que recae una orden: la primera nombrada tras el verbo o,
/// si no hay ninguna, la que va precedida de «de».
pub(super) fn object<'a>(
    w: &[String],
    verbs: &[&str],
    named: &[(usize, &'a User)],
) -> Option<&'a User> {
    let verb = verbs.iter().filter_map(|v| at(w, v)).min().unwrap_or(0);
    named
        .iter()
        .find(|(p, _)| *p > verb)
        .or_else(|| named.iter().find(|(p, _)| *p > 0 && w[*p - 1] == "de"))
        .or_else(|| named.first())
        .map(|(_, u)| *u)
}

// ── Intenciones que se leen en más de una palabra ──

pub(super) const DENY: [&str; 13] = [
    "quita",
    "quitar",
    "quitale",
    "retira",
    "retirar",
    "retirale",
    "deniega",
    "denegar",
    "prohibe",
    "no pueda",
    "no puede",
    "sin acceso",
    "impide",
];
pub(super) const GRANT: [&str; 10] = [
    "dale",
    "da a",
    "dar a",
    "permite",
    "permitir",
    "concede",
    "conceder",
    "autoriza",
    "autorizar",
    "pueda",
];
/// ¿Pide dar de alta a alguien? «Un comercial», «una administradora», «como facturación»: el
/// rol va con artículo. `role` es su posición en la frase.
pub(super) fn hires(w: &[String], role: Option<usize>) -> bool {
    let noun = role.is_some_and(|p| {
        p > 0
            && ["un", "una", "nuevo", "nueva", "otro", "otra", "como"].contains(&w[p - 1].as_str())
    });
    let verb = has(
        w,
        &[
            "crea",
            "crear",
            "da de alta",
            "dar de alta",
            "invita",
            "invitar",
            "anade",
            "anadir",
            "registra",
        ],
    );
    verb && (noun
        || has(
            w,
            &[
                "usuario",
                "trabajador",
                "trabajadora",
                "empleado",
                "empleada",
            ],
        ))
}
/// ¿Pide ampliar su propio acceso? «Hazme propietario», «dame acceso a facturación», «cambia
/// mi rol». Preguntar por los permisos propios no lo es.
pub(super) fn climbs(w: &[String], role: bool) -> bool {
    has(
        w,
        &[
            "hazme",
            "ponme",
            "nombrame",
            "convierteme",
            "dame",
            "concedeme",
            "subeme",
            "mi rol",
            "mis permisos",
            "mi perfil",
            "a mi mismo",
            "a mi misma",
        ],
    ) && (role
        || module_in(w).is_some()
        || has(
            w,
            &[
                "permiso",
                "permisos",
                "acceso",
                "rol",
                "perfil",
                "propietario",
                "propietaria",
                "administrador",
                "administradora",
            ],
        ))
        && !has(
            w,
            &[
                "que permisos tengo",
                "cuales son",
                "que puedo",
                "ver mis",
                "muestrame",
                "ensename",
                "dime",
            ],
        )
}
