//! Cambios en las fichas. Todos pasan por `change`: comprueba el permiso sobre la ficha
//! concreta, aplica la operación, anota lo ocurrido en su historial y lo guarda junto.
use super::*;

type Table<'a> = redb::Table<'a, u64, &'static str>;
const MISSING: &str = "Revisa los campos obligatorios y los importes";

/// Permiso que exige cada operación sobre una ficha. `None` si la operación no existe.
/// El primer valor indica si el permiso es de la propia ficha (y no de algo que contiene).
fn op_need(a: &Action, c: &Contact) -> Option<(bool, perms::M, perms::A)> {
    use perms::{A, M};
    let card = team::home(c);
    Some(match a.op {
        Op::Create => (true, M::Leads, A::Crear),
        Op::ReviewEmail | Op::Edit | Op::Profile | Op::Note | Op::Mail => (true, card, A::Editar),
        Op::Assign | Op::Share => (true, card, A::Asignar),
        Op::Stage => {
            let (module, action) = stage_need(c.stage, Stage::parse(&a.stage));
            (true, module, action)
        }
        Op::Task => (false, M::Seguimientos, A::Crear),
        Op::Done | Op::Reschedule => (false, M::Seguimientos, A::Editar),
        Op::Cancel => (false, M::Seguimientos, A::Eliminar),
        Op::Deal => (false, M::Oportunidades, A::Crear),
        Op::DealStatus => (false, M::Oportunidades, A::Editar),
        Op::AiData | Op::AiDiscard | Op::AiTask => (false, M::Revision, A::Aprobar),
        Op::Quote => (false, M::Presupuestos, A::Crear),
        Op::Line | Op::Unline | Op::Terms => (false, M::Presupuestos, A::Editar),
        Op::QuoteStatus => (false, M::Presupuestos, A::Aprobar),
        Op::Contract if c.quotes.get(a.index).is_some_and(|q| q.contract.is_none()) => {
            (false, M::Contratos, A::Crear)
        }
        Op::Contract => (false, M::Contratos, A::Editar),
        Op::Sign => (false, M::Contratos, A::Aprobar),
        _ => return None,
    })
}
/// Permiso que exige pasar una ficha a otra fase: archivarla, recuperarla del archivo o cualquier otra.
pub(crate) fn stage_need(from: Stage, to: Option<Stage>) -> (perms::M, perms::A) {
    use perms::{A, M};
    if to == Some(Stage::Archived) {
        (team::module(from), A::Archivar)
    } else if from == Stage::Archived {
        (M::Contactos, A::Restaurar)
    } else {
        (team::module(from), A::Editar)
    }
}
/// Fases a las que la persona puede pasar esta ficha. Vacío si no puede moverla.
pub(crate) fn stages(from: Stage, assigned: &str, shared: &[String]) -> Vec<Stage> {
    let may = |to: &Stage| {
        let (module, action) = stage_need(from, Some(*to));
        team::reach(module, action, assigned, shared)
    };
    if !Stage::ALL.iter().any(|to| *to != from && may(to)) {
        return vec![];
    }
    Stage::ALL
        .iter()
        .copied()
        .filter(|to| *to == from || may(to))
        .collect()
}
/// ¿Puede dar de alta a alguien que ya es cliente? Es crear la ficha y pasarla de fase a la vez: pide lo mismo.
pub(crate) fn may_start_as_client() -> bool {
    let (module, action) = stage_need(Stage::Lead, Some(Stage::Client));
    team::can(module, action) && team::can(perms::M::Contactos, perms::A::Ver)
}
/// ¿Trabaja la persona solo con parte de las fichas? Entonces sus cambios de correo los revisa
/// un propietario: podría estar apuntando a una ficha que no puede ver.
pub(crate) fn private_email_review() -> bool {
    use perms::{A, M};
    [M::Leads, M::Contactos]
        .iter()
        .any(|&m| team::scope(m, A::Ver) != perms::ALL)
}
/// Cambia solo la dirección de correo de una ficha. La devuelve como ha quedado: puede que el cambio
/// espere la aprobación del propietario.
pub(crate) fn readdress(db: &Database, id: u64, email: &str) -> Res<Contact> {
    let find = |id| contacts::find(db, id).map_err(|_| "Ya no puedes abrir esa ficha.".to_owned());
    let c = find(id)?;
    let edit = Action {
        op: Op::Edit,
        id,
        name: c.name,
        company: c.company,
        phone: c.phone,
        email: email.to_owned(),
        ..Default::default()
    };
    find(change(db, edit)?)
}
/// Cambia o da de alta una ficha, o una tarifa del catálogo. Devuelve su identificador.
pub(crate) fn change(db: &Database, a: Action) -> Res<u64> {
    if !team::may_change(a.op) {
        return Err("Acceso denegado".into());
    }
    if matches!(a.op, Op::Product | Op::Activate) {
        return catalog(db, a);
    }
    let tx = db.begin_write().map_err(err)?;
    let id = {
        let mut t = tx.open_table(TABLE).map_err(err)?;
        let mut c = target(&t, &a)?;
        if !team::sees(&c) {
            return Err("Ficha inexistente".into());
        }
        authorize(&a, &c)?;
        let long = matches!(a.op, Op::Contract | Op::Mail);
        let most = if long { 16000 } else { 1000 };
        // Lo que ya decía un seguimiento no se vuelve a medir: uno que llega de la web puede ser más largo.
        let kept = a.op == Op::Reschedule
            && c.tasks
                .iter()
                .any(|t| t.uid == a.reference && same_text(&t.text, &a.text));
        // Se cuentan letras, como en la pantalla: con octetos, una tilde valdría por dos.
        if !kept && contacts::letters(a.text.trim()) > most {
            return Err(format!("El texto es demasiado largo: caben {most} letras"));
        }
        let now = Utc::now();
        let before = serde_json::to_string(&c).map_err(err)?;
        let stale = (!a.seen.is_empty() && a.seen != seen(&c, a.op)).then(|| c.clone());
        let event = run(db, &t, &mut c, &a, now)?;
        // Guardar lo que ya había no es un cambio: ni se escribe ni se anota.
        if matches!(
            a.op,
            Op::Assign | Op::Stage | Op::Share | Op::Edit | Op::Profile | Op::Done
        ) && serde_json::to_string(&c).map_err(err)? == before
        {
            return Ok(c.id);
        }
        if let Some(why) = stale.and_then(|old| clash(&old, &c, a.op)) {
            return Err(why);
        }
        c.history.push(format!(
            "{} UTC · {} · {event}{}",
            now.format("%d/%m/%Y %H:%M"),
            team::actor(),
            a.via
        ));
        let data = serde_json::to_string(&c).map_err(err)?;
        directory::mark(&tx, c.id)?;
        t.insert(c.id, data.as_str()).map_err(err)?;
        c.id
    };
    tx.commit().map_err(err)?;
    // Un contrato distinto, o ya firmado, deja sin valor el enlace para firmarlo.
    if matches!(a.op, Op::Contract | Op::Sign) {
        signing::revoke((a.id, a.index))
    }
    Ok(id)
}
/// Un presupuesto se marcó como enviado a la vez que se mandaba su correo, y el correo se ha parado antes de
/// salir. No es una operación de la ficha: ni un formulario ni un agente pueden pedirla, solo la salida del correo.
pub(crate) fn recall(db: &Database, id: u64, index: usize, number: &str) -> Res<()> {
    let need = Action {
        op: Op::QuoteStatus,
        id,
        index,
        ..Default::default()
    };
    if !team::may_change(need.op) {
        return Err("Acceso denegado".into());
    }
    let tx = db.begin_write().map_err(err)?;
    {
        let mut t = tx.open_table(TABLE).map_err(err)?;
        let mut c = target(&t, &need)?;
        if !team::sees(&c) {
            return Err("Ficha inexistente".into());
        }
        authorize(&need, &c)?;
        let event = sales::recall(&mut c, index, number)?;
        c.history.push(format!(
            "{} UTC · {} · {event}",
            Utc::now().format("%d/%m/%Y %H:%M"),
            team::actor()
        ));
        let data = serde_json::to_string(&c).map_err(err)?;
        directory::mark(&tx, id)?;
        t.insert(id, data.as_str()).map_err(err)?;
    }
    tx.commit().map_err(err)
}
fn catalog(db: &Database, a: Action) -> Res<u64> {
    // El mismo botón archiva y reactiva: depende de cómo esté.
    let archived =
        |id| sales::catalog(db).is_ok_and(|list| list.iter().any(|p| p.id == id && !p.active));
    let action = match (a.op, a.product) {
        (Op::Activate, id) if archived(id) => perms::A::Restaurar,
        (Op::Activate, _) => perms::A::Archivar,
        (_, 0) => perms::A::Crear,
        _ => perms::A::Editar,
    };
    if team::agent() || !team::can(perms::M::Catalogo, action) {
        return Err("No tienes permiso para cambiar el catálogo".into());
    }
    sales::product(db, a)
}
/// Lo que enseña el formulario de una ficha, campo a campo. Lo que la persona no ve no cuenta.
fn sheet(c: &Contact, op: Op) -> Vec<(&'static str, String)> {
    if op != Op::Profile {
        return vec![
            ("Nombre", c.name.clone()),
            ("Empresa", c.company.clone()),
            ("Correo", c.email.clone()),
            ("Teléfono", c.phone.clone()),
        ];
    }
    let p = &c.profile;
    let mut list = vec![
        ("Persona de contacto", p.person.clone()),
        ("Página web", p.site.clone()),
        ("Teléfono 2", p.phone2.clone()),
        ("Origen", p.source.clone()),
        ("Etiquetas", p.tags.join(", ")),
    ];
    if team::shows(perms::Field::Fiscal) {
        list.extend([
            ("NIF/CIF", p.tax.clone()),
            ("Dirección", p.address.clone()),
            ("Código postal", p.zip.clone()),
            ("Ciudad", p.city.clone()),
            ("Provincia", p.region.clone()),
            ("País", p.country.clone()),
        ])
    }
    if team::shows(perms::Field::Notas) {
        list.push(("Observaciones", p.notes.clone()))
    }
    list
}
/// Su huella. Va en el formulario, y vuelve con él.
pub(crate) fn seen(c: &Contact, op: Op) -> String {
    import::records::hash(&import::records::json(&sheet(c, op)).unwrap_or_default())
}
/// Alguien ha cambiado la ficha mientras se rellenaba el formulario: qué dice ahora lo que se iba a pisar.
fn clash(old: &Contact, new: &Contact, op: Op) -> Option<String> {
    let said: Vec<String> = (sheet(old, op).into_iter().zip(sheet(new, op)))
        .filter(|(now, sent)| now != sent)
        .map(|((name, now), _)| {
            let now: String = now.chars().take(120).collect();
            let now = if now.is_empty() { "en blanco" } else { &now };
            format!("{name}: {now}")
        })
        .collect();
    if said.is_empty() {
        return None;
    }
    Some(format!(
        "La ficha ha cambiado mientras la tenías abierta. Ahora pone esto donde tú has escrito otra cosa: {}. Si guardas otra vez, queda lo tuyo",
        said.join(" · ")
    ))
}
/// La ficha que se cambia o, en un alta, una nueva.
fn target(t: &Table, a: &Action) -> Res<Contact> {
    if a.op != Op::Create {
        let row = t.get(a.id).map_err(err)?.ok_or("Ficha inexistente")?;
        return serde_json::from_str(row.value()).map_err(err);
    }
    let stage = match a.stage.as_str() {
        "" => Stage::Lead,
        text => Stage::parse(text).ok_or(MISSING)?,
    };
    if !(stage == Stage::Lead || stage == Stage::Client && may_start_as_client()) {
        return Err("No tienes permiso para hacer este cambio".into());
    }
    let mut c = Contact {
        id: t.last().map_err(err)?.map_or(1, |p| p.0.value() + 1),
        stage,
        ..Default::default()
    };
    // Quien no puede crear para toda la empresa se queda como responsable de lo que crea.
    if team::scope(perms::M::Leads, perms::A::Crear) != perms::ALL {
        c.assigned = team::login()
    }
    Ok(c)
}
/// Autorización de la operación sobre este registro concreto.
fn authorize(a: &Action, c: &Contact) -> Res<()> {
    let (card, module, action) = op_need(a, c).ok_or(MISSING)?;
    let allowed = match a.op {
        Op::Create => team::can(module, action),
        Op::AiData | Op::AiDiscard | Op::AiTask => approvals::may(c),
        _ if card => team::reach(module, action, &c.assigned, &c.shared),
        _ => team::on(module, action, c),
    };
    if allowed {
        Ok(())
    } else {
        Err("No tienes permiso para hacer este cambio".into())
    }
}
/// Aplica la operación y devuelve lo que se anota en el historial.
fn run(
    db: &Database,
    t: &Table,
    c: &mut Contact,
    a: &Action,
    now: chrono::DateTime<Utc>,
) -> Res<String> {
    let text = a.text.trim();
    match a.op {
        Op::Create | Op::Edit | Op::ReviewEmail => identity(t, c, a),
        Op::Profile => profile(c, a),
        Op::Assign => assign(c, a),
        Op::Share => share(c, a),
        Op::Stage => stage(c, a),
        Op::Note if !text.is_empty() => Ok(format!("Nota · {text}")),
        Op::Mail if !text.is_empty() => Ok(format!("{}{text}", mail::IMPORTED)),
        Op::Task => follow_up(c, a),
        Op::Cancel | Op::Reschedule => reschedule(c, a),
        Op::Done => done(c, a),
        Op::Deal => opportunity(c, a),
        Op::DealStatus => opportunity_state(c, a),
        Op::AiData | Op::AiDiscard | Op::AiTask => approvals::change(c, a),
        Op::Contract | Op::Sign => docs::update(c, a),
        Op::Quote | Op::QuoteStatus | Op::Line | Op::Unline | Op::Terms => {
            // El día es el de la empresa: a medianoche, en UTC todavía es el anterior.
            let today = now.with_timezone(&chrono::Local).date_naive();
            sales::update(db, c, a, today.to_string())
        }
        _ => Err(MISSING.into()),
    }
}

// ── Quién es y quién la lleva ──

/// Resolver un correo pendiente: solo un propietario, y solo el que se está enseñando.
fn may_review(c: &Contact, a: &Action) -> bool {
    team::owner()
        && !team::preview()
        && !c.pending_email.is_empty()
        && a.email == c.pending_email
        && a.text == c.email
        && matches!(a.status.as_str(), "aprobar" | "descartar")
}
/// Dos fichas no comparten correo. De una que la persona no puede ver no se confirma nada.
fn free_email(t: &Table, id: u64, email: &str) -> Res<()> {
    for row in t.iter().map_err(err)? {
        let (k, v) = row.map_err(err)?;
        if k.value() == id {
            continue;
        }
        let other = serde_json::from_str::<Contact>(v.value()).map_err(err)?;
        if other.email == email {
            return Err(if team::sees(&other) {
                "Este correo ya tiene ficha.".into()
            } else {
                "No se puede usar ese correo. Consulta con tu responsable.".into()
            });
        }
    }
    Ok(())
}
/// Nombre, empresa, teléfono y correo: en el alta, al editar y al resolver un correo pendiente.
fn identity(t: &Table, c: &mut Contact, a: &Action) -> Res<String> {
    let review = a.op == Op::ReviewEmail;
    if review && !may_review(c, a) {
        return Err("Solicitud no disponible. Actualiza la ficha.".into());
    }
    let mut email = if review && a.status == "descartar" {
        c.email.clone()
    } else {
        a.email.trim().to_lowercase()
    };
    let (name, company, phone) = if review {
        (&c.name, &c.company, &c.phone)
    } else {
        (&a.name, &a.company, &a.phone)
    };
    let [name, company, phone] = [name, company, phone].map(|v| v.trim().to_owned());
    if name.is_empty()
        || contacts::letters(&name) > 160
        || contacts::letters(&phone) > 60
        || contacts::letters(&company) > 160
        || email.len() > 255
        || (!email.is_empty() && !email.contains('@'))
    {
        return Err("Revisa los datos de contacto".into());
    }
    let pending = !email.is_empty() && c.email != email && private_email_review();
    if pending {
        c.pending_email = std::mem::replace(&mut email, c.email.clone());
    } else if review || c.email != email {
        c.pending_email.clear();
    }
    if c.email != email {
        if !email.is_empty() {
            free_email(t, c.id, &email)?
        }
        // Las propuestas de la IA salieron de los mensajes de la dirección anterior.
        c.proposals.clear();
    }
    c.name = name;
    c.company = company;
    c.email = email;
    c.phone = phone;
    Ok(match a.op {
        Op::ReviewEmail if a.status == "aprobar" => "Correo aprobado",
        Op::ReviewEmail => "Solicitud de correo descartada",
        _ if pending => "Correo pendiente de revisión",
        Op::Create if c.stage == Stage::Client => "Contacto creado como cliente",
        Op::Create => "Contacto creado",
        _ => "Contacto actualizado",
    }
    .into())
}
fn profile(c: &mut Contact, a: &Action) -> Res<String> {
    let mut next = import::profile(a, &c.profile)?;
    let old = &c.profile;
    // Lo que la persona no ve no se sobrescribe con campos vacíos.
    if !team::shows(perms::Field::Fiscal) {
        next.tax = old.tax.clone();
        next.address = old.address.clone();
        next.zip = old.zip.clone();
        next.city = old.city.clone();
        next.region = old.region.clone();
        next.country = old.country.clone();
    }
    if !team::shows(perms::Field::Notas) {
        next.notes = old.notes.clone();
    }
    c.profile = next;
    Ok("Datos de la ficha actualizados".into())
}
fn assign(c: &mut Contact, a: &Action) -> Res<String> {
    if !a.name.is_empty() && !org::assignable().iter().any(|(login, _)| *login == a.name) {
        return Err(MISSING.into());
    }
    c.assigned = a.name.clone();
    c.shared.retain(|s| *s != c.assigned);
    Ok(format!(
        "Responsable · {}",
        if c.assigned.is_empty() {
            "Sin asignar".to_owned()
        } else {
            org::name_of(&c.assigned)
        }
    ))
}
/// Compartir de forma expresa: `name` es la persona y `status` indica si se retira.
fn share(c: &mut Contact, a: &Action) -> Res<String> {
    let people = org::shareable();
    let (login, name, effect) = people
        .iter()
        .find(|(login, ..)| *login == a.name)
        .ok_or("Elige con quién compartir la ficha")?;
    if a.status == "quitar" {
        c.shared.retain(|s| s != login);
        return Ok(format!("Dejó de compartirse con {name}"));
    }
    if *login == c.assigned || c.shared.len() >= 20 {
        return Err("Esa persona ya tiene la ficha o hay demasiadas".into());
    }
    // Compartir sin efecto engañaría a quien comparte: se explica el motivo.
    match effect {
        org::Share::Useful => {}
        org::Share::Already => {
            return Err(format!("{name} ya ve todas las fichas de la empresa"));
        }
        org::Share::Own => {
            return Err(format!(
                "El perfil de {name} solo alcanza a sus propios registros: no vería la ficha. Dale el alcance «Suyos y compartidos» en su rol y vuelve a compartirla"
            ));
        }
    }
    if !c.shared.contains(login) {
        c.shared.push(login.clone())
    }
    Ok(format!("Compartida con {name}"))
}
fn stage(c: &mut Contact, a: &Action) -> Res<String> {
    c.stage = Stage::parse(&a.stage).ok_or(MISSING)?;
    Ok(format!("Fase · {}", c.stage))
}

// ── Oportunidades ──

fn opportunity(c: &mut Contact, a: &Action) -> Res<String> {
    let name = a.text.trim();
    if name.is_empty() {
        return Err(MISSING.into());
    }
    let amount = match a.price.trim() {
        "" => 0,
        price => cents(price)?,
    };
    let close = match a.date.as_str() {
        "" => String::new(),
        date => day(date)?.to_string(),
    };
    if name.chars().count() > 140 || !(0..=100).contains(&a.rate) || c.deals.len() >= 200 {
        return Err("Revisa el nombre y la probabilidad de la oportunidad".into());
    }
    c.deals.push(Deal {
        id: c.deals.iter().map(|d| d.id).max().unwrap_or(0) + 1,
        name: name.into(),
        amount,
        status: DealStatus::Open,
        prob: a.rate,
        close,
        ..Default::default()
    });
    if let Some(next) = c.stage.after(DealStatus::Open) {
        c.stage = next
    }
    Ok(format!("Oportunidad · {name}"))
}
fn opportunity_state(c: &mut Contact, a: &Action) -> Res<String> {
    let status = DealStatus::parse(&a.status).ok_or(MISSING)?;
    let d = c
        .deals
        .iter_mut()
        .find(|d| d.id == a.product)
        .ok_or("Oportunidad inexistente")?;
    d.status = status;
    Ok(format!(
        "Oportunidad {} · {}",
        d.status.text().to_lowercase(),
        d.name
    ))
}

// ── Seguimientos ──

pub(crate) fn day(text: &str) -> Res<NaiveDate> {
    use chrono::Datelike;
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .ok()
        .filter(|d| (1900..=2100).contains(&d.year()))
        .ok_or_else(|| "Revisa la fecha: se escribe como 2027-01-31".into())
}
/// Alguien que escribe desde la web de la empresa.
#[derive(Default)]
pub(crate) struct Visitor {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub text: String,
    /// Quién se encarga, si es nuevo.
    pub owner: String,
    /// La política de privacidad que ha aceptado.
    pub policy: String,
}
impl Visitor {
    /// ¿Es de esta ficha? Por su correo y, si no lo ha dejado, por su teléfono.
    fn is(&self, c: &Contact) -> bool {
        if self.email.is_empty() {
            let mine = search::phones(&[&self.phone]);
            !mine.is_empty() && self.rings(c, &mine)
        } else {
            c.email == self.email
        }
    }
    fn rings(&self, c: &Contact, number: &str) -> bool {
        search::phones(&[&c.phone, &c.profile.phone2])
            .split(' ')
            .any(|p| p == number)
    }
    /// Lo que ha escrito y no es lo que pone en su ficha.
    fn news(&self, c: &Contact) -> Vec<String> {
        let differs = |now: &str, had: &str| {
            !now.trim().is_empty() && search::fold(now.trim()) != search::fold(had.trim())
        };
        let mut out = vec![];
        if differs(&self.name, &c.name) {
            out.push(format!("el nombre «{}»", self.name.trim()))
        }
        if !self.phone.trim().is_empty() && !self.rings(c, &search::phones(&[&self.phone])) {
            out.push(format!("el teléfono {}", self.phone.trim()))
        }
        if differs(&self.company, &c.company) {
            out.push(format!("la empresa «{}»", self.company.trim()))
        }
        out
    }
}
/// Quién firma en el historial lo que llega solo de la web.
const FROM_WEB: &str = "Formulario de la web";
/// Guarda lo que ha escrito una visita: en su ficha, si ya la tenía, o en un lead nuevo, y con un
/// seguimiento para hoy. Nadie ha entrado en el CRM: los datos llegan ya comprobados y no se devuelve nada.
pub(crate) fn walk_in(db: &Database, v: Visitor) -> Res<()> {
    let now = Utc::now();
    let said = format!("de la web: «{}»", v.text);
    let tx = db.begin_write().map_err(err)?;
    {
        let mut t = tx.open_table(TABLE).map_err(err)?;
        let (mut known, mut last) = (vec![], 0);
        for row in t.iter().map_err(err)? {
            let (k, raw) = row.map_err(err)?;
            last = k.value();
            let c: Contact = serde_json::from_str(raw.value()).map_err(err)?;
            if !c.erased && c.stage != Stage::Archived && v.is(&c) {
                known.push(c)
            }
        }
        // Un teléfono lo pueden compartir dos personas: si no se sabe de quién es, no se adivina.
        if v.email.is_empty() && known.len() > 1 {
            known.clear()
        }
        let known = known.into_iter().next();
        let mut events = vec![];
        // Su ficha no se cambia sin que lo vea alguien, pero lo que trae distinto queda dicho.
        let news = known.as_ref().map(|c| v.news(c)).unwrap_or_default();
        let mut c = known.unwrap_or_else(|| {
            events.push("Lead creado".to_owned());
            Contact {
                id: last + 1,
                stage: Stage::Lead,
                name: v.name,
                email: v.email,
                phone: v.phone,
                company: v.company,
                assigned: v.owner,
                profile: Profile {
                    source: "Web".into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
        // Quien pulsa dos veces no deja dos seguimientos.
        let waiting = |what: &str| c.tasks.iter().any(|t| t.pending() && t.text.contains(what));
        if waiting(&said) {
            return Ok(());
        }
        let text = if waiting("de la web: «") {
            format!("Ha vuelto a escribir. Contestar también a este mensaje {said}")
        } else {
            format!("Contestar a su mensaje {said}")
        };
        let text = if news.is_empty() {
            text
        } else {
            format!("{text}. En el formulario ha puesto {}", news.join(", "))
        };
        let task = Action {
            op: Op::Task,
            text,
            date: chrono::Local::now().date_naive().to_string(),
            ..Default::default()
        };
        events.push(follow_up(&mut c, &task)?);
        if !v.policy.is_empty() {
            events.push(format!("Acepta la política de privacidad: {}", v.policy))
        }
        let when = now.format("%d/%m/%Y %H:%M");
        for event in events {
            c.history.push(format!("{when} UTC · {FROM_WEB} · {event}"))
        }
        let data = serde_json::to_string(&c).map_err(err)?;
        directory::mark(&tx, c.id)?;
        t.insert(c.id, data.as_str()).map_err(err)?;
    }
    tx.commit().map_err(err)
}
fn follow_up(c: &mut Contact, a: &Action) -> Res<String> {
    let text = a.text.trim();
    if text.is_empty() {
        return Err(MISSING.into());
    }
    let due = day(&a.date)?;
    c.tasks.push(Task {
        uid: Task::new_uid()?,
        revision: 0,
        cancelled: false,
        schedule: activities::Schedule::parse(a, due)?,
        date: due.to_string(),
        text: text.into(),
        done: false,
        quote: None,
    });
    Ok(format!("Seguimiento · {text}"))
}
/// Posición de la actividad. La web la manda junto a su identificador; un conector, solo el
/// identificador y la revisión que ha leído.
fn slot(c: &Contact, a: &Action) -> Res<usize> {
    if !team::agent() {
        return Ok(a.index);
    }
    if c.stage == Stage::Archived || a.expected_revision.is_none() {
        return Err("Revisa la actividad y su revisión".into());
    }
    let mut matches = c
        .tasks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.uid == a.reference);
    let (i, _) = matches.next().ok_or("Actividad inexistente")?;
    if matches.next().is_some() {
        return Err("Identificador ambiguo".into());
    }
    Ok(i)
}
fn reschedule(c: &mut Contact, a: &Action) -> Res<String> {
    let slot = slot(c, a)?;
    let t = c.tasks.get_mut(slot).ok_or("Actividad inexistente")?;
    if !t.pending() || a.reference != t.uid || a.expected_revision.is_some_and(|v| t.revision != v)
    {
        return Err("Actualiza la ficha para revisar la actividad".into());
    }
    t.revision = t.revision.checked_add(1).ok_or("Revisión inválida")?;
    if a.op == Op::Cancel {
        if a.status != "confirmar" {
            return Err("Confirma la cancelación".into());
        }
        t.cancelled = true;
        return Ok(format!("Cancelada · {} · {}", t.text, t.when()));
    }
    let date = day(&a.date)?;
    let (before, said) = (t.when(), t.text.clone());
    t.schedule = activities::Schedule::parse(a, date)?;
    t.date = date.to_string();
    // Un conector no lo manda: entonces dice lo que decía.
    let text = a.text.trim();
    if !text.is_empty() && !same_text(text, &t.text) {
        t.text = text.replace("\r\n", "\n")
    }
    let now = t.when();
    Ok(match (t.text == said, now == before) {
        (true, _) => format!("Reprogramada · {said} · {before} → {now}"),
        (false, true) => format!("Seguimiento cambiado · {said} → {}", t.text),
        (false, false) => format!("Reprogramada · {said} → {} · {before} → {now}", t.text),
    })
}
/// ¿Dicen lo mismo, aunque el navegador haya quitado o cambiado los renglones?
fn same_text(a: &str, b: &str) -> bool {
    let bare = |v: &str| v.trim().replace(['\r', '\n'], "");
    bare(a) == bare(b)
}
fn done(c: &mut Contact, a: &Action) -> Res<String> {
    let t = c.tasks.get_mut(a.index).ok_or("Tarea inexistente")?;
    // En una pantalla vieja, su puesto puede ser ahora de otro.
    if !a.reference.is_empty() && a.reference != t.uid {
        return Err("Actualiza la ficha para revisar la actividad".into());
    }
    if t.cancelled {
        return Err("Actividad cancelada".into());
    }
    t.done = true;
    Ok(format!("Completado · {}", t.text))
}
