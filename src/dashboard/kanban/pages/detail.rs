//! La ficha de un proyecto y el formulario con el que se crea o se edita.
use super::{ops::ProjectOp, *};
use perms::{A, M};

pub(super) fn phases(cols: &[String], p: &Project) -> String {
    order(cols.len())
        .filter(|i| *i != 3 || p.tasks.iter().all(|t| t.1))
        .map(|i| option(i, &cols[i], i == p.phase))
        .collect()
}
fn form(key: &str, p: &Project, op: ProjectOp) -> String {
    format!(
        "<form method=post action='{BASE}'><input type=hidden name=op value='{op}'><input type=hidden name=key value='{}'><input type=hidden name=rev value={}><input type=hidden name=back value=card>",
        esc(key),
        p.log.len()
    )
}
/// `clients`: en uno nuevo, el campo para elegir cliente. `shown`: cómo se llama el que no tiene nombre propio. `assigns`: si la persona puede elegir quién lo lleva.
pub(super) fn editor(
    key: &str,
    p: &Project,
    cols: &[String],
    clients: &str,
    shown: &str,
    assigns: bool,
) -> String {
    let new = key.is_empty();
    let op = if new {
        ProjectOp::Create
    } else {
        ProjectOp::Edit
    };
    let mut out = form(key, p, op);
    out += &format!(
        "<label class=wide>Nombre del proyecto<input {} name=title maxlength=140 value='{}' placeholder='{}'></label>",
        // El de un presupuesto se llama como su concepto mientras no se le ponga otro nombre.
        if shown.is_empty() { "required" } else { "" },
        esc(&p.title),
        if shown.is_empty() {
            "Ej. Rediseño de tienda online".into()
        } else {
            esc(shown)
        }
    );
    if new {
        out += clients
    }
    let mut rest = String::new();
    if assigns {
        rest += "<label class=wide data-owner>Responsable del proyecto<select name=assigned><option value=''>Quien lleve al cliente o sin asignar</option>";
        for (login, name) in org::assignable() {
            rest += &option(esc(&login), &name, login == p.assigned)
        }
        rest += "</select></label>"
    }
    let opts: String = PRIORITY
        .iter()
        .enumerate()
        .map(|(i, l)| option(i, l, p.priority == i))
        .collect();
    rest += &format!(
        "<label>Columna<select name=phase>{}</select></label><label>Prioridad<select name=priority>{opts}</select></label><label>Inicio<input name=start type=date value='{}'></label><label>Etiqueta<input name=tag maxlength=32 value='{}' placeholder='Diseño, desarrollo…'></label>",
        phases(cols, p),
        esc(&p.start),
        esc(&p.tag)
    );
    let plain = Project::default();
    let used = [&p.assigned, &p.start, &p.tag]
        .iter()
        .any(|v| !v.is_empty())
        || p.priority != plain.priority;
    out += &format!(
        "<label>Entrega<input name=due type=date value='{}'></label><label class=wide>Descripción<textarea name=brief rows=3 maxlength=3000>{}</textarea></label>{}<button class='wide primary'>{}</button></form>",
        esc(&p.due),
        esc(&p.brief),
        ui::more(&rest, used),
        if new {
            "Crear proyecto"
        } else {
            "Guardar cambios"
        }
    );
    out
}
pub(in crate::dashboard::kanban) fn duration(m: u32) -> String {
    format!("{} h {:02} min", m / 60, m % 60)
}
impl Item<'_> {
    /// Principio del formulario de una operación sobre este proyecto.
    fn form(&self, op: ProjectOp) -> String {
        form(self.key, self.p, op)
    }
}
pub(super) fn detail(r: &Item, cols: &[String]) -> String {
    let mut h = heading(r, cols) + &customer(r);
    if r.p.archived {
        if r.reach(A::Restaurar) {
            h += &format!(
                "{}<button>Reactivar proyecto</button></form>",
                r.form(ProjectOp::Restore)
            )
        }
        return h + "<p>Proyecto archivado.</p>";
    }
    // Quien no puede cambiar algo ve los datos, sin su formulario. Las tareas tienen su propio permiso, y
    // archivar también.
    let edits = r.reach(A::Editar) && !team::preview();
    let tasks = r.reach(team::measure(M::Proyectos)) && !team::preview();
    h += "<div class=kdetail><section>";
    h += &plan(r, tasks);
    h += &activity(r, edits);
    h += "</section><section><article><h2>Detalles</h2>";
    h += &if edits {
        let shown = if r.p.title.is_empty() { r.title } else { "" };
        editor(r.key, r.p, cols, "", shown, r.reach(A::Asignar))
    } else {
        facts(r, cols)
    };
    h += "</article>";
    h += &time(r, edits);
    h += &attachments(r, edits);
    if r.reach(A::Archivar) {
        h += &format!(
            "<details><summary>Archivar proyecto</summary><p>Sale del tablero y pasa a «Archivo». No se borra nada y se puede reactivar.</p>{}<button class=danger>Archivar</button></form></details>",
            r.form(ProjectOp::Archive)
        )
    }
    h + "</section></div>"
}
/// Los datos del proyecto para quien no los cambia. Sin los que estén vacíos.
fn facts(r: &Item, cols: &[String]) -> String {
    let p = r.p;
    let day = |v: &str| {
        if v.is_empty() {
            String::new()
        } else {
            ui::date(v)
        }
    };
    let rows: String = [
        ("Responsable", esc(&person(r))),
        ("Columna", esc(&cols[p.phase])),
        ("Prioridad", PRIORITY[p.priority].to_owned()),
        ("Inicio", day(&p.start)),
        ("Entrega", day(&p.due)),
        ("Etiqueta", esc(&p.tag)),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| format!("<dt>{k}<dd>{v}"))
    .collect();
    format!("<dl class=kv>{rows}</dl>")
}
fn heading(r: &Item, cols: &[String]) -> String {
    let p = r.p;
    format!(
        "{}<div class=kheading><div><small>{} · {}</small><h1>{}</h1></div><b class='kp p{}'>{}</b></div>{}",
        ui::back(BASE, "Todos los proyectos"),
        esc(r.customer()),
        esc(&cols[p.phase]),
        esc(r.title),
        p.priority,
        PRIORITY[p.priority],
        // Escribir al cliente del proyecto, con el proyecto en el asunto.
        r.client
            .filter(|c| !c.email.is_empty() && !team::preview())
            .map_or(String::new(), |c| {
                let link = crate::mail::write_link(c.id, r.title, "btn sm");
                if link.is_empty() {
                    link
                } else {
                    format!("<p class=toolbar>{link}</p>")
                }
            })
    )
}
/// Cliente, responsable y presupuesto de origen. Un proyecto interno no los tiene.
fn customer(r: &Item) -> String {
    let Some(c) = r.client else {
        return String::new();
    };
    let mut h = format!(
        "<p>{} · Responsable · {}</p>",
        if team::sees(c) {
            format!("<a href='/crm/f/{}'>{}</a>", c.id, esc(&c.name))
        } else {
            esc(&c.name)
        },
        esc(&person(r))
    );
    if let Some((i, _)) = r.quote.filter(|_| team::on(M::Presupuestos, A::Ver, c)) {
        h += &format!(
            "<a class=link href='/crm/p/{}/{i}'>Presupuesto y contrato · {} →</a>",
            c.id,
            esc(r.key)
        )
    }
    h
}

// ── Trabajo ──

/// Tareas principales, con su posición.
fn main_tasks(p: &Project) -> impl Iterator<Item = (usize, &(String, bool))> {
    p.tasks
        .iter()
        .enumerate()
        .filter(|(i, _)| !p.parent.contains_key(i))
}
/// `live`: si la persona puede trabajar en las tareas de este proyecto.
fn plan(r: &Item, live: bool) -> String {
    let p = r.p;
    let mut h = format!(
        "<article><h2>Plan de trabajo</h2><p class=terms>{}</p>{}",
        esc(&p.brief),
        progress(p)
    );
    for (i, _) in main_tasks(p) {
        h += &task(r, i, false, live);
        for (child, _) in p.parent.iter().filter(|(_, parent)| **parent == i) {
            h += &task(r, *child, true, live)
        }
    }
    if live && p.phase != 3 && team::can(M::Tareas, A::Crear) {
        h += &format!(
            "{}<label class=wide>Nueva tarea<input required maxlength=160 name=task></label><label>Depende de<select name=parent><option value=''>Tarea principal</option>",
            r.form(ProjectOp::Task)
        );
        for (i, t) in main_tasks(p) {
            h += &option(i, &t.0, false)
        }
        h += "</select></label><button>Añadir tarea</button></form>"
    }
    h + "</article>"
}
fn task(r: &Item, i: usize, sub: bool, live: bool) -> String {
    let p = r.p;
    let (name, done) = &p.tasks[i];
    let sub = if sub { "ksub" } else { "" };
    let mark = if *done {
        ui::icon("check")
    } else {
        String::new()
    };
    if !live || !team::can(M::Tareas, A::Editar) {
        let (class, state) = if *done {
            (" class=done", "Hecha")
        } else {
            ("", "Pendiente")
        };
        return format!(
            "<div class='ktask {sub}'><p{class} title='{state}'><span>{mark}</span>{}</p></div>",
            esc(name)
        );
    }
    // No se completa mientras le queden subtareas pendientes.
    let waits = p
        .parent
        .iter()
        .any(|(child, parent)| *parent == i && !p.tasks[*child].1);
    format!(
        "<div class='ktask {sub}'>{}<button name=toggle value={i} aria-pressed='{done}' {}><span>{mark}</span>{}</button></form></div>",
        r.form(ProjectOp::Task),
        if waits { "disabled" } else { "" },
        esc(name)
    )
}
fn activity(r: &Item, edits: bool) -> String {
    let mut h = String::from("<article><h2>Actividad</h2>");
    if edits {
        h += &format!(
            "{}<label class=wide>Comentario<input maxlength=1000 required name=text></label><button>Comentar</button></form>",
            r.form(ProjectOp::Comment)
        )
    }
    for line in r.p.log.iter().rev() {
        h += &format!("<p class=klog>{}</p>", logged(line))
    }
    h + "</article>"
}
/// Un apunte del historial. Los del alta y los cambios acaban con la fecha de entrega.
fn logged(line: &str) -> String {
    let Some((at, rest)) = dates::split(line) else {
        return esc(line);
    };
    let rest = match rest.rsplit_once(" · ") {
        Some((head, "")) => head.to_owned(),
        Some((head, due)) if NaiveDate::parse_from_str(due, "%F").is_ok() => {
            format!("{head} · entrega {}", ui::date(due))
        }
        _ => rest.to_owned(),
    };
    format!("{} · {}", dates::moment(at), esc(&rest))
}
/// Tiempo registrado y, para quien ve importes, lo que cuesta.
fn time(r: &Item, edits: bool) -> String {
    let mut h = format!("<article><h2>Tiempo · {}</h2>", duration(r.p.minutes));
    if edits {
        h += &format!(
            "{}<label>Minutos<input name=minutes type=number min=1 max=1440 required></label><label>Concepto<input name=text maxlength=160></label><button>Registrar tiempo</button></form>",
            r.form(ProjectOp::Time)
        )
    }
    if r.reach(A::Importes) {
        h += &costs(r, edits)
    }
    h + "</article>"
}
fn costs(r: &Item, edits: bool) -> String {
    let p = r.p;
    let cost = (i128::from(p.minutes) * i128::from(p.rate) + 30) / 60;
    let amount = r.quote.map_or(p.budget, |(_, q)| q.total - q.tax);
    let margin = i128::from(amount) - cost;
    let mut h = format!(
        "<details><summary>Rentabilidad · privada</summary><p>Base sin IVA · {}<br>Coste de horas · {}<br>Margen estimado · {}</p>",
        web::kept(web::amount(amount)),
        web::kept(web::amount(cost as i64)),
        web::kept(web::amount(margin as i64))
    );
    if !edits {
        return h + &format!("<p>Coste por hora · {}</p></details>", web::amount(p.rate));
    }
    h += &format!(
        "{}<label>Coste por hora (€)<input name=rate inputmode=decimal required value='{}'></label>",
        r.form(ProjectOp::Cost),
        facturas::decimal(p.rate)
    );
    h += &if r.quote.is_none() {
        format!(
            "<label>Presupuesto neto (€)<input name=budget inputmode=decimal required value='{}'></label>",
            facturas::decimal(p.budget)
        )
    } else {
        "<input type=hidden name=budget value=0>".to_owned()
    };
    h + "<button>Guardar costes</button></form></details>"
}
/// Archivos, si la persona llega a los documentos, y enlaces.
fn attachments(r: &Item, edits: bool) -> String {
    let (p, key) = (r.p, r.key);
    let docs = |a| team::can(M::Documentos, a);
    let mut h = String::from("<article><h2>Enlaces y archivos</h2>");
    for file in p.files.iter().filter(|_| docs(A::Ver)) {
        h += &if docs(A::Descargar) {
            format!(
                "<a class=kdownload href='{BASE}/{key}/archivo/{}'>{}{} · {} KB</a>",
                esc(&file.id),
                ui::icon("download"),
                esc(&file.name),
                file.size.div_ceil(1024)
            )
        } else {
            format!(
                "<p class=klog>{} · {} KB</p>",
                esc(&file.name),
                file.size.div_ceil(1024)
            )
        };
    }
    if edits && p.files.len() < 12 && docs(A::Crear) {
        h += &format!(
            "<form method=post enctype='multipart/form-data' action='{BASE}/{key}/adjuntar/{}'><label class=wide>PDF, JPEG o PNG · hasta 5 MB<input type=file name=file accept='.pdf,.jpg,.jpeg,.png' required></label><button>Adjuntar archivo</button></form>",
            p.log.len()
        )
    }
    for (i, (name, url)) in p.links.iter().enumerate() {
        h += &format!(
            "<div class=klinks><a class=link href='{}' target=_blank rel='noopener noreferrer'>{} ↗</a>{}</div>",
            esc(url),
            esc(name),
            if edits {
                format!(
                    "{}<button class='kquiet sm' name=remove value={i}>Retirar enlace</button></form>",
                    r.form(ProjectOp::Unlink)
                )
            } else {
                String::new()
            }
        )
    }
    if edits {
        h += &format!(
            "{}<label>Nombre<input name=text maxlength=100 required></label><label>Enlace, con su https://<input type=url name=url required maxlength=1500></label><button>Vincular</button></form>",
            r.form(ProjectOp::Link)
        )
    } else if !h.contains("klinks") && !h.contains("klog") && !h.contains("kdownload") {
        h += "<p>No hay enlaces ni archivos.</p>"
    }
    h + "</article>"
}
