//! Proyectos y tareas. Varias filas pueden formar un proyecto: la primera lo describe y las
//! siguientes solo aportan tareas y horas. Se apuntan al plan al terminar el archivo.
use super::clients::HIDDEN;
use super::*;

type Tasks = Vec<(String, bool)>;
const OTHER: &str = "pertenece a otro proyecto";
const BY_TITLE: &str = "el nombre y el cliente";
/// Tareas que admite un proyecto.
const MAX_TASKS: usize = 200;
const CLIENT: usize = 1;
const TITLE: usize = 7;
pub(super) static SHAPE: Shape = Shape {
    names: &[
        BY_EXT,
        "el cliente",
        "la fecha de inicio",
        "la fecha de vencimiento",
        "el presupuesto",
        "la descripción",
        "el coste por hora",
        "el nombre",
        "el estado",
        "la prioridad",
        "la etiqueta",
        "el responsable",
    ],
    key: BY_TITLE,
    uniq: "",
    alike: "El nombre y el cliente coinciden con los de la fila {} de este archivo, con otro identificador externo: son dos proyectos.",
    own: TITLE,
    say: &[TITLE, CLIENT],
    pair: None,
    sums: &[],
};
/// Lo que distingue a un proyecto: su clave es el nombre y el cliente (`#` y su ficha o, si no la tiene, cómo se le
/// cita). `id`, su posición entre los del CRM.
pub(super) fn thing(id: u64, client: &str, sheet: &kanban::Sheet) -> Thing {
    let number = |v: i64| if v == 0 { 0 } else { sum(v) };
    let facts = [
        mark(&sheet.ext),
        mark(client),
        mark(&sheet.start),
        mark(&sheet.due),
        number(sheet.budget),
        mark(&sheet.brief),
        number(sheet.rate),
        mark(&sheet.title),
        number(sheet.phase as i64),
        number(sheet.priority as i64),
        mark(&sheet.tag),
        mark(&sheet.assigned),
    ];
    let mut all = Facts::default();
    all[..facts.len()].copy_from_slice(&facts);
    let key = exact(&format!("{}|{}", facts[CLIENT], facts[TITLE]));
    Thing {
        id: (id, 0),
        key: if facts[TITLE] == 0 { 0 } else { key },
        facts: all,
        name: sheet.title.clone(),
        ..Thing::default()
    }
}

/// Proyecto en construcción.
pub(super) struct Project {
    /// Fila que lo describe.
    row: u32,
    client: Target,
    label: String,
    sheet: kanban::Sheet,
}

/// La primera fila de un proyecto. Las demás corren su suerte.
#[derive(Clone)]
pub(super) struct Lead {
    row: u32,
    title: String,
    /// Su identificador externo o, si no lo trae, el de la primera que lo traiga.
    ext: String,
    /// Posición de su proyecto entre los que se crean, si entra.
    project: Option<usize>,
    status: Outcome,
    dup: Option<Dup>,
}

/// Tareas de la fila: una en «Tarea» o varias en «Tareas».
fn tasks(r: &mut Row) -> Tasks {
    let mut tasks: Tasks = vec![];
    let single = r.text("tarea");
    let done = r
        .typed("tarea_hecha", false, values::boolean)
        .unwrap_or(false);
    if !single.is_empty() {
        tasks.push((single, done))
    }
    let many = r.text("tareas");
    // Nuestra exportación pone una por renglón, con su casilla: ahí un punto y coma es parte de la tarea.
    let boxes = many.starts_with("[ ] ") || many.starts_with("[x] ");
    let marks: &[char] = if boxes { &['\n'] } else { &[';', '\n'] };
    for t in many.split(marks) {
        let (t, done) = match t.trim() {
            t if !boxes => (t, false),
            t => match t.strip_prefix("[x] ") {
                Some(t) => (t.trim(), true),
                None => (t.trim_start_matches("[ ]").trim(), false),
            },
        };
        if t.chars().count() > 160 {
            r.error(
                "tareas",
                format!(
                    "Tareas: «{}» supera los 160 caracteres de una tarea.",
                    short(t)
                ),
            )
        } else if !t.is_empty() {
            tasks.push((t.to_owned(), done))
        }
    }
    tasks
}
fn finish(tasks: &mut Tasks) {
    for t in tasks {
        t.1 = true
    }
}
/// Datos del proyecto que solo se leen en su primera fila.
fn sheet(r: &mut Row, columns: &[String]) -> kanban::Sheet {
    let brief = r.text("descripcion");
    let phase = column(r, columns);
    let priority = match r.text("prioridad") {
        v if v.is_empty() => 0,
        v => priority(&fold(&v)).unwrap_or_else(|| {
            r.error(
                "prioridad",
                format!(
                    "Prioridad: «{}» no existe. Valores admitidos: Normal, Baja, Alta o Urgente.",
                    short(&v)
                ),
            );
            0
        }),
    };
    let start = r.date("inicio", false);
    let due = r.date("vencimiento", false);
    if !start.is_empty() && !due.is_empty() && start > due {
        r.error(
            "vencimiento",
            "Fecha de vencimiento: es anterior a la fecha de inicio.".into(),
        )
    }
    let assigned = r.user("responsable");
    let tag = r.text("etiqueta");
    let rate = r.money("coste_hora", false).unwrap_or(0);
    let budget = r.money("presupuesto", false).unwrap_or(0);
    if rate < 0 || budget < 0 {
        r.error("presupuesto", "Los costes no pueden ser negativos.".into())
    }
    let archived = r
        .typed("archivado", false, values::boolean)
        .unwrap_or(false);
    kanban::Sheet {
        archived,
        assigned,
        tag,
        priority,
        phase,
        start,
        due,
        brief,
        rate,
        budget,
        ..Default::default()
    }
}
/// Columna del tablero donde empieza el proyecto.
fn column(r: &mut Row, columns: &[String]) -> usize {
    let v = r.text("estado");
    if v.is_empty() {
        return 0;
    }
    phase(&fold(&v), columns)
        .filter(|i| *i < columns.len())
        .unwrap_or_else(|| {
            r.error(
                "estado",
                format!(
                    "Estado: «{}» no es una columna del tablero. Columnas: {}.",
                    short(&v),
                    columns.join(", ")
                ),
            );
            0
        })
}

impl Job<'_> {
    pub(super) fn projects(&mut self, r: &mut Row) -> Res<(String, Verdict)> {
        let title = r.text("proyecto");
        let ext = r.id("id_externo");
        let tasks = tasks(r);
        let style = self.input.numbers;
        let minutes = r
            .typed("horas", false, |c| values::minutes(c, style))
            .unwrap_or(0);
        if !r.filled("proyecto") && !ext.is_empty() {
            return Ok(self.unnamed(r, &ext, tasks, minutes));
        }
        let at = match self.leader(r, &title, &ext) {
            Some(at) => at,
            None => {
                let (label, verdict) =
                    self.project(r, title.clone(), ext.clone(), (tasks, minutes))?;
                let entered = verdict.status == Outcome::New && !r.failed();
                let lead = Lead {
                    row: r.n,
                    title: title.clone(),
                    ext: fold(&ext),
                    project: entered.then(|| self.projects.len() - 1),
                    status: if r.failed() {
                        Outcome::Failed
                    } else {
                        verdict.status
                    },
                    dup: verdict.dup.clone().filter(|d| !d.weak),
                };
                self.lead(r, &title, &ext, lead);
                return Ok((label, verdict));
            }
        };
        let lead = self.seen.leads[at].clone();
        if !ext.is_empty() {
            let of = self.group(r, &ext);
            self.seen.coded.insert(of, at);
        }
        let (label, mut verdict) = self.follow(r, &lead, tasks, minutes);
        let lost = self.unlike(r.n, lead.row);
        if verdict.status == Outcome::New && !lost.is_empty() {
            verdict.note(format!(
                "De esta fila no se guarda lo que trae distinto de aquella: {}.",
                lost.join(", ")
            ))
        }
        Ok((label, verdict))
    }
    /// Una fila con nombre quitada a mano también dice de quién son las que la siguen sin él.
    pub(super) fn skip_project(&mut self, r: &Row) {
        let mut r = r.again();
        let (title, ext) = (r.text("proyecto"), r.id("id_externo"));
        if r.filled("proyecto") {
            let lead = Lead {
                row: r.n,
                title: title.clone(),
                ext: fold(&ext),
                project: None,
                status: Outcome::Excluded,
                dup: None,
            };
            self.lead(&r, &title, &ext, lead)
        }
    }
    /// Apunta la primera fila de un proyecto. Las que vengan sin nombre, con su identificador externo y su cliente, son
    /// de él, entre o no. Las que lo traigan, solo si no tiene errores ni la han quitado.
    fn lead(&mut self, r: &Row, title: &str, ext: &str, lead: Lead) {
        let at = self.seen.leads.len();
        if !ext.is_empty() {
            let of = self.group(r, ext);
            self.seen.coded.insert(of, at);
        }
        if matches!(
            lead.status,
            Outcome::New | Outcome::Duplicate | Outcome::Undecided
        ) {
            let of = self.group(r, title);
            self.seen.titled.entry(of).or_default().push(at)
        }
        self.seen.leads.push(lead)
    }
    /// La primera fila del proyecto de esta: la que tiene su cliente, su nombre y su código. Con otro código son dos.
    /// Si lo trae solo una de las dos, es el mismo.
    fn leader(&mut self, r: &Row, title: &str, ext: &str) -> Option<usize> {
        let of = self.group(r, title);
        let (leads, ext) = (&mut self.seen.leads, fold(ext));
        let same = self.seen.titled.get(&of)?;
        if ext.is_empty() {
            return same.last().copied();
        }
        let has = |ext: &str| same.iter().copied().rfind(|at| leads[*at].ext == ext);
        let at = has(&ext).or_else(|| has(""))?;
        leads[at].ext = ext;
        Some(at)
    }
    /// Una fila sin nombre corre la suerte de la última que lo traía. Si no hay ninguna, es del proyecto del CRM
    /// con su identificador externo y su cliente.
    fn unnamed(&mut self, r: &mut Row, ext: &str, tasks: Tasks, minutes: u32) -> (String, Verdict) {
        let of = self.group(r, ext);
        if let Some(at) = self.seen.coded.get(&of) {
            let lead = self.seen.leads[*at].clone();
            return self.follow(r, &lead, tasks, minutes);
        }
        let Some(title) = self.coded_project(r, ext) else {
            r.error("proyecto", "Falta el nombre del proyecto.".into());
            return (String::new(), Verdict::error());
        };
        let label = title.to_owned();
        let dup = Hit::sure((0, 0), BY_EXT).dup(String::new(), label.clone(), vec![]);
        let mut verdict = Verdict::new_record();
        verdict.create_anyway(dup, vec![Action::Skip], Action::Skip);
        (label, verdict)
    }
    /// Lo que pasa con una fila más de un proyecto: lo mismo que con la primera.
    fn follow(
        &mut self,
        r: &mut Row,
        lead: &Lead,
        tasks: Tasks,
        minutes: u32,
    ) -> (String, Verdict) {
        if let Some(i) = lead.project {
            // El código que no traía la primera lo pone la que lo trae, si no es de otro.
            let ext = r.again().id("id_externo");
            let mut lost = Verdict::new_record();
            if self.projects[i].sheet.ext.is_empty() && !ext.is_empty() {
                let seen = self.ix.all.coded(mark(&ext)).next().map(|_| OTHER);
                let secret = self.ix.k_hidden.get(&ext).map(|_| "no se puede usar");
                if !self.ext_taken(&ext, seen.or(secret).map(str::to_owned), &mut lost) {
                    self.seen.ext.insert(&ext, r.n);
                    self.projects[i].sheet.ext = ext
                }
            }
            let project = &mut self.projects[i];
            let mut verdict = add(project, r, tasks, minutes);
            verdict.notes.append(&mut lost.notes);
            return (project.sheet.title.clone(), verdict);
        }
        let mut verdict = Verdict::new_record();
        verdict.status = lead.status;
        verdict.act = Action::Skip;
        let ends = match lead.status {
            Outcome::Duplicate => {
                verdict.dup = lead.dup.clone();
                verdict.can.push(Action::Skip);
                "no se importa"
            }
            Outcome::Undecided => {
                verdict.act = Action::Review;
                "está por decidir: con esta se hará lo que elijas en aquella"
            }
            status => {
                let ends = if status == Outcome::Excluded {
                    "has excluido"
                } else {
                    "tiene errores"
                };
                r.error("proyecto", format!("Falta el nombre del proyecto. Por el identificador externo es el de la fila {}, que {ends}.", lead.row));
                return (lead.title.clone(), Verdict::error());
            }
        };
        verdict.note(format!(
            "Es del proyecto de la fila {}, que {ends}.",
            lead.row
        ));
        (lead.title.clone(), verdict)
    }
    /// Los datos del proyecto que trae esta fila y no son los de su primera fila.
    fn unlike(&self, n: u32, first: u32) -> Vec<&'static str> {
        let (Some(row), Some(first)) = (self.order.at(n), self.order.at(first)) else {
            return vec![];
        };
        let rel = SHAPE.rel(&self.row(row).facts, &self.row(first).facts);
        rel.news(&SHAPE).filter(|what| *what != BY_EXT).collect()
    }
    /// Nombre del proyecto del CRM con este identificador externo y el cliente de la fila. Si uno de los dos no
    /// tiene cliente, basta el identificador.
    fn coded_project(&self, r: &Row, ext: &str) -> Option<&str> {
        let who = mark(&self.cited(&mut r.again()));
        let mut same = self.ix.all.coded(mark(ext));
        same.rfind(|p| owned(who, p)).map(|p| &*p.name)
    }
    /// Un proyecto que ninguna fila anterior ha creado.
    fn project(
        &mut self,
        r: &mut Row,
        title: String,
        mut ext: String,
        (mut tasks, minutes): (Tasks, u32),
    ) -> Res<(String, Verdict)> {
        if title.is_empty() {
            r.error("proyecto", "Falta el nombre del proyecto.".into())
        }
        let mut sheet = sheet(r, &self.ix.columns);
        let (client, client_name, _) = self.client(r, Need::Optional)?;
        let label = if client_name.is_empty() {
            title.clone()
        } else {
            format!("{title} · {client_name}")
        };
        if r.failed() {
            return Ok((label, Verdict::error()));
        }
        let mut verdict = Verdict::new_record();
        if client != Target::None && !sheet.assigned.is_empty() {
            sheet.assigned.clear();
            verdict.note("Responsable: en los proyectos de cliente manda el responsable de la ficha; el del archivo no se aplica.")
        }
        if sheet.phase == 3 && tasks.iter().any(|t| !t.1) {
            finish(&mut tasks);
            verdict.note("El proyecto llega como terminado: sus tareas se marcan como completadas.")
        }
        if !self.new_project(r.n, &ext, &mut verdict) {
            return Ok((label, verdict));
        }
        verdict.status = Outcome::New;
        let other = self.ix.all.coded(mark(&ext)).next();
        let other = other.map(|_| OTHER.to_owned());
        if self.ext_taken(&ext, other, &mut verdict) {
            ext.clear()
        }
        if let Target::Id(id) = client {
            sheet.client = id
        }
        if client == Target::None && sheet.assigned.is_empty() {
            sheet.assigned = self.input.mine.clone()
        }
        self.create_client(r, client)?;
        let sheet = kanban::Sheet {
            title,
            ext,
            tasks,
            minutes,
            ..sheet
        };
        self.seen.ext.insert(&sheet.ext, r.n);
        self.projects.push(Project {
            row: r.n,
            client,
            label: label.clone(),
            sheet,
        });
        Ok((label, verdict))
    }
    /// Lleva al plan los proyectos ya completos, con las tareas de todas sus filas.
    pub(super) fn emit_projects(&mut self) -> Res<()> {
        for p in std::mem::take(&mut self.projects) {
            self.emit(&Op::Project {
                row: p.row,
                client: p.client,
                label: p.label,
                sheet: p.sheet,
            })?;
            self.counts.records_new += 1
        }
        Ok(())
    }
    /// Lo que distingue a la fila, antes de comprobarla. Una sin nombre es de otra: no dice nada.
    pub(super) fn project_thing(&self, r: &mut Row, sketch: &mut Sketch) -> Thing {
        if !r.filled("proyecto") {
            // Si es de una que trae el nombre, no entra por sí misma.
            sketch.out = true;
            return Thing::default();
        }
        let sheet = kanban::Sheet {
            title: r.text("proyecto"),
            ext: r.id("id_externo"),
            ..sheet(r, &self.ix.columns)
        };
        let client = self.cited(r);
        thing(0, &client, &sheet)
    }
    /// El que tiene su nombre y su cliente, si nada la contradice, o su nombre y su código si uno de los dos no dice
    /// el cliente.
    pub(super) fn natural_project(&self, at: usize) -> Option<Tie> {
        let row = self.row(at);
        let open = |p: &&Thing| {
            let same = p.facts[TITLE] == row.facts[TITLE];
            same && (p.facts[CLIENT] == 0 || row.facts[CLIENT] == 0)
        };
        let coded = self.ix.all.coded(row.ext()).rfind(open);
        let coded = coded.map(|p| Tie::new(p.id, BY_EXT, Rank::Own, self.against(at, p)));
        self.namesake(at, BY_TITLE, |_, _| true).or(coded)
    }
    /// El que se llama igual con otros datos, o el que solo lleva su código.
    pub(super) fn doubtful_project(&self, at: usize) -> Option<Hit> {
        let all = &self.ix.all;
        let fit = |p: &Thing, by| SHAPE.fit(self.against(at, p), by);
        let coded = self.trusted(at).and_then(|id| all.find(id));
        let named = self.nearest(at).map(|n| n.0);
        match (named, coded) {
            (Some(p), code) if p.ext() == 0 || code.is_none() => {
                Some(Hit::like(p.id, BY_TITLE, fit(p, BY_TITLE)))
            }
            (named, code) => {
                let p = code?;
                Some(Hit::code(p.id, fit(p, BY_EXT), named.is_none()))
            }
        }
    }
    /// ¿Se crea el proyecto? No, si ya está. Si solo se le parece, cuando se ha decidido crearlo igualmente: importar no
    /// cambia los que hay. De los que la persona no ve solo cuenta el identificador externo, y sin decir de cuál es.
    fn new_project(&self, n: u32, ext: &str, verdict: &mut Verdict) -> bool {
        let Known::Hit(hit) = self.known(n, verdict) else {
            let secret = self.ix.k_hidden.get(ext).is_some();
            if secret && self.ix.all.coded(mark(ext)).next().is_none() {
                verdict.refuse(HIDDEN);
                return false;
            }
            return true;
        };
        let (Some(known), Some(at)) = (self.ix.all.find(hit.id), self.order.at(n)) else {
            return true;
        };
        let mut can = hit.offered();
        can.retain(|a| matches!(a, Action::Create | Action::Skip));
        let act = self.decide(n, hit.weak, &can);
        let new: Vec<_> = self.against(at, known).news(&SHAPE).collect();
        if act == Action::Skip && !new.is_empty() {
            verdict.note(format!(
                "Importar no cambia los proyectos que ya están en el CRM. No se guarda lo que trae distinto: {}.",
                new.join(", ")
            ))
        }
        verdict.create_anyway(hit.dup(String::new(), known.name.clone(), vec![]), can, act)
    }
    /// Clave común de las filas de un mismo proyecto: su cliente y su nombre. Las que no lo traen, su identificador
    /// externo (`what`).
    fn group(&self, r: &Row, what: &str) -> String {
        format!("{}|{}", self.cited(&mut r.again()), fold(what))
    }
}
/// ¿Es de este cliente el proyecto? Si uno de los dos no lo dice, puede serlo.
fn owned(client: u64, project: &Thing) -> bool {
    let its = project.facts[CLIENT];
    its == 0 || client == 0 || its == client
}
/// Suma a un proyecto en construcción las tareas y las horas de otra de sus filas.
fn add(project: &mut Project, r: &mut Row, mut tasks: Tasks, minutes: u32) -> Verdict {
    let sheet = &mut project.sheet;
    if !r.failed() && sheet.tasks.len() + tasks.len() > MAX_TASKS {
        r.error(
            "tarea",
            "El proyecto supera las 200 tareas admitidas.".into(),
        )
    }
    if r.failed() {
        return Verdict::error();
    }
    sheet.minutes = sheet.minutes.saturating_add(minutes);
    if sheet.phase == 3 {
        finish(&mut tasks)
    }
    sheet.tasks.extend(tasks);
    let mut verdict = Verdict::new_record();
    verdict.note(format!("Se añade al proyecto de la fila {}.", project.row));
    verdict
}
