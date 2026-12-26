//! Lo que una persona puede hacer con un agente: guardarlo, ejecutarlo, pararlo o eliminarlo.
use super::*;

choices! {
    /// Lo que se puede hacer con un agente.
    pub(super) enum BotOp {
        Save = "save",
        Run = "run",
        Enable = "enable",
        Pause = "pause",
        /// Generar o reemplazar el secreto del webhook.
        Rotate = "rotate",
        Delete = "delete",
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct FormData {
    op: BotOp,
    id: u64,
    revision: u64,
    name: String,
    kind: String,
    url: String,
    model: String,
    secret: String,
    template: String,
    pointer: String,
    header: String,
    job: String,
    scope: String,
    instructions: String,
    mode: String,
    interval: String,
    hour: String,
    confirm: String,
    #[serde(flatten)]
    flags: std::collections::HashMap<String, String>,
}
impl FormData {
    /// Permiso que exige lo que se pide.
    pub(super) fn need(&self) -> perms::A {
        use perms::A;
        match self.op {
            BotOp::Save if self.id == 0 => A::Crear,
            BotOp::Save => A::Editar,
            BotOp::Run => A::Ejecutar,
            BotOp::Delete => A::Eliminar,
            // Cambian cuándo y cómo se ejecuta.
            BotOp::Enable | BotOp::Pause | BotOp::Rotate | BotOp::Unknown => A::Configurar,
        }
    }
}
fn save(items: &mut Vec<Bot>, mut f: FormData) -> Check<u64> {
    let new = f.id == 0;
    if new {
        if items.len() >= 32 {
            return Err("Máximo de 32 agentes");
        }
        f.id = u64::from_be_bytes(random()?).max(1);
        if items.iter().any(|b| b.id == f.id) {
            return Err("Reintenta el alta");
        }
        items.push(Bot {
            id: f.id,
            ..Bot::default()
        });
    }
    let b = items
        .iter_mut()
        .find(|b| b.id == f.id)
        .ok_or("Agente inexistente")?;
    if b.busy || b.revision != f.revision {
        return Err("Actualiza la página cuando termine la ejecución");
    }
    if f.name.trim().is_empty()
        || f.name.len() > 100
        || f.instructions.trim().is_empty()
        || f.instructions.len() > 6000
    {
        return Err("Revisa el nombre y las instrucciones");
    }
    let mode = Mode::parse(&f.mode).ok_or("Modo no disponible")?;
    let interval = f.interval.parse::<i64>().unwrap_or_default();
    if mode == Mode::Interval && !(1..=43200).contains(&interval) {
        return Err("Intervalo entre 1 y 43200 minutos");
    }
    if matches!(mode, Mode::Daily | Mode::Weekdays)
        && chrono::NaiveTime::parse_from_str(&f.hour, "%H:%M").is_err()
    {
        return Err("Hora no válida");
    }
    let mut api = Api {
        kind: Kind::parse(&f.kind).unwrap_or_default(),
        url: f.url.trim().into(),
        model: f.model.trim().into(),
        secret: f.secret.trim().into(),
        header: f.header.trim().into(),
        template: f.template,
        pointer: f.pointer.trim().into(),
        ..Default::default()
    };
    if let Some(p) = f.kind.strip_prefix("central:") {
        // Usa la clave de la empresa: en el agente solo queda qué proveedor y qué modelo.
        let key = p.to_owned();
        if !api.secret.is_empty() {
            return Err(
                "Este proveedor ya está configurado en Ajustes. Deja vacía la clave del agente.",
            );
        }
        ia::usable(&key, &api.model)?;
        api = Api {
            kind: Kind::Central,
            url: key,
            model: api.model,
            ..Default::default()
        };
    } else {
        if api.secret.is_empty() {
            if new
                || api.endpoint() != b.api.endpoint()
                || api.kind != b.api.kind
                || api.header != b.api.header
            {
                return Err("Introduce la clave al crear un agente o cambiar de destino");
            }
            api.secret = b.api.secret.clone();
        }
        api.validate()?;
        if f.name.contains(&api.secret) || f.instructions.contains(&api.secret) {
            return Err("No incluyas la clave en el nombre ni en las instrucciones");
        }
    }
    b.api = api;
    b.name = f.name.trim().into();
    b.instructions = f.instructions.trim().into();
    // Una función desconocida se queda sin valor y no pasa la comprobación de `allowed`.
    b.job = Job::parse(&f.job).unwrap_or_default();
    b.modules = MODULES
        .iter()
        .filter(|(k, _)| f.flags.get(*k).is_some_and(|s| s == "on"))
        .map(|(k, _)| k.to_string())
        .collect();
    b.scope = Scope::parse(&f.scope)
        .filter(|s| s.needs().iter().all(|m| b.has(m)))
        .ok_or("Comprueba los módulos requeridos por el filtro de fichas")?;
    if !b.allowed() {
        return Err(
            "Activa los módulos necesarios para esta función. Consulta la lista del formulario.",
        );
    }
    if b.mode != mode {
        b.hook_hash.clear();
        b.events.clear()
    }
    b.mode = mode;
    b.interval = interval;
    b.hour = f.hour;
    b.next = 0;
    b.active = false;
    b.revision += 1;
    b.runs.clear();
    Ok(b.id)
}
/// Hace lo que se pide. Devuelve el agente (0 si se ha eliminado) y, si se ha generado, el secreto
/// del webhook, que solo se enseña una vez.
pub(super) fn carry_out(hub: Arc<Hub>, db: Db, f: FormData) -> Check<(u64, Option<String>)> {
    let id = f.id;
    let mut once = None;
    let id = match f.op {
        BotOp::Save => hub.edit(|items| save(items, f))?,
        BotOp::Run => {
            if !hub
                .items
                .lock()
                .map_err(|_| FAIL)?
                .iter()
                .any(|b| b.id == id && b.revision == f.revision)
            {
                return Err("Actualiza la página");
            }
            launch(hub, db, id, Source::Manual, String::new(), None)?;
            id
        }
        _ => hub.edit(|items| {
            let i = items
                .iter()
                .position(|b| b.id == id && b.revision == f.revision && !b.busy)
                .ok_or("Actualiza la página cuando termine la ejecución")?;
            let b = &mut items[i];
            match f.op {
                BotOp::Delete if f.confirm == "yes" => {
                    items.remove(i);
                    return Ok(0);
                }
                BotOp::Rotate if b.mode == Mode::Webhook => {
                    let t = token()?;
                    b.hook_hash = Sha256::digest(t.as_bytes()).to_vec();
                    once = Some(t);
                    b.events.clear()
                }
                BotOp::Enable if b.mode != Mode::Manual => {
                    if b.mode == Mode::Webhook && b.hook_hash.is_empty() {
                        return Err("Genera primero la clave para la otra aplicación");
                    }
                    b.active = true;
                    b.next = b.following(Utc::now().timestamp());
                }
                BotOp::Pause => {
                    b.active = false;
                    b.next = 0
                }
                _ => return Err("Operación no válida"),
            }
            b.revision += 1;
            Ok(id)
        })?,
    };
    Ok((id, once))
}
