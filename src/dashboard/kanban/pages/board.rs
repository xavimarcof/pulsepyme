//! El tablero de proyectos, su cabecera con filtros y la entrada a las demás vistas.
use super::{
    calendar::calendar,
    detail::{detail, editor, phases},
    ops::ProjectOp,
    *,
};
use perms::{A, M};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct View {
    pub(super) open: String,
    pub(super) view: String,
    pub(super) q: String,
    pub(super) filter: String,
    pub(super) month: String,
    /// Qué columna y qué página de ella, si no cabe entera, o qué tarjeta hay que enseñar.
    g: usize,
    p: usize,
    ver: String,
}
impl View {
    /// Lo que se está buscando, para los enlaces a otro mes o a otra vista.
    pub(super) fn keep(&self) -> String {
        [("q", &self.q), ("filter", &self.filter)]
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("&amp;{k}={}", web::urlencode(v)))
            .collect()
    }
}
/// Cada vista es un módulo.
fn allowed(view: &str) -> bool {
    match view {
        "calendar" => team::can(M::Calendario, A::Ver),
        "gantt" => team::can(M::Gantt, A::Ver),
        _ => team::can(M::Tablero, A::Ver),
    }
}
pub async fn projects(State(db): State<Db>, Query(mut view): Query<View>) -> Answer<Html<String>> {
    // Si falta la vista pedida, se abre la primera permitida.
    if view.open.is_empty() && !allowed(&view.view) {
        match ["", "calendar", "gantt"].into_iter().find(|v| allowed(v)) {
            Some(v) => view.view = v.into(),
            None => return Err(DENY),
        }
    }
    if view.open == "new" && !team::can(M::Proyectos, A::Crear) {
        return Err(DENY);
    }
    let s = read(&db).map_err(|_| FAIL)?;
    let cols = columns(&s);
    let empty = Project::default();
    if view.open == "new" {
        let (finder, clients) = clients(&db, &view.q)?;
        return Ok(page(format!(
            "<div class=knew>{}<h1>Nuevo proyecto</h1>{finder}<article><small>Los proyectos de cliente se asignan al responsable de su ficha.</small>{}</article></div>",
            ui::back(BASE, "Tablero"),
            editor(
                "",
                &empty,
                &cols,
                &clients,
                "",
                team::can(M::Proyectos, A::Asignar)
            )
        )));
    }
    let linked = s.projects.values().map(|p| p.client).collect();
    let cs = crate::directory::project_pool(&db, &linked).map_err(|_| FAIL)?;
    let all = items(&s, &cs, &empty);
    let today = chrono::Local::now().date_naive();
    if !view.open.is_empty() {
        let r = all
            .iter()
            .find(|r| r.key == view.open)
            .ok_or(StatusCode::NOT_FOUND)?;
        return Ok(page(detail(r, &cols)));
    }
    let board = Board {
        view: &view,
        all: &all,
        cols: &cols,
        day: today.to_string(),
    };
    let rows = board.rows();
    let mut h = board.heading() + &board.figures() + &board.filters();
    if rows.is_empty() {
        h += &board.nothing()
    }
    h += &if matches!(view.view.as_str(), "calendar" | "gantt") {
        calendar(&rows, &view, today)?
    } else {
        board.lanes(&rows) + &board.settings()
    };
    Ok(page(h))
}
/// El buscador de clientes, si no caben todos en la lista, y el campo para elegir uno.
fn clients(db: &Database, q: &str) -> Answer<(String, String)> {
    let seen = crate::directory::visible(db).map_err(|_| FAIL)?;
    let mut rows: Vec<_> = seen.iter().collect();
    let mut finder = String::new();
    if rows.len() > web::CHOICES || !q.trim().is_empty() {
        finder = ui::finder(
            BASE,
            ("open", "new"),
            "Buscar cliente",
            "Nombre, empresa o teléfono",
            q,
        )
    }
    let find = search::Query::new(q);
    if !find.is_empty() {
        rows.retain(|r| r.found(&find));
        if rows.is_empty() {
            finder += "<p role=status>Ningún cliente coincide con la búsqueda.</p>"
        }
    }
    rows.sort_by_cached_key(|r| search::fold(&r.name));
    let (options, rest) = web::people(&rows);
    let inner = format!("<option value=0>Proyecto interno</option>{options}");
    // Si la búsqueda deja a uno solo, ya está elegido.
    let inner = if !find.is_empty() && rows.len() == 1 {
        inner.replacen(
            &format!("<option value={}>", rows[0].id),
            &format!("<option value={} selected>", rows[0].id),
            1,
        )
    } else {
        inner
    };
    let field =
        format!("<label class=wide>Cliente<select name=client>{inner}</select></label>{rest}");
    Ok((finder, field))
}
fn page(body: String) -> Html<String> {
    Html(web::page(&format!(
        "<style>{}</style><div class=kan>{body}<p id=knotice role=status></p></div><script>{SCRIPT}</script>",
        *ui::KANBAN
    )))
}
struct Board<'a> {
    view: &'a View,
    /// Todos los proyectos que ve la persona, sin filtrar.
    all: &'a [Item<'a>],
    cols: &'a [String],
    /// Hoy.
    day: String,
}
impl Board<'_> {
    fn archive(&self) -> bool {
        self.view.view == "archive"
    }
    /// Título, acciones y pestañas con las vistas permitidas.
    fn heading(&self) -> String {
        let mut h = format!(
            "<div class=kheading><div><small class=eyebrow>Operaciones</small><h1>Proyectos</h1></div><div class=acts>{}{}</div></div><div class=kviews>",
            import::links("proyectos", "proyectos"),
            if team::can(M::Proyectos, A::Crear) {
                format!(
                    "<a class='btn primary' href='{BASE}?open=new'>{}Nuevo proyecto</a>",
                    ui::icon("plus")
                )
            } else {
                String::new()
            }
        );
        for (k, n, glyph) in [
            ("", "Tablero", "columns-3"),
            ("calendar", "Calendario", "calendar-days"),
            ("gantt", "Cronograma", "chart-gantt"),
            ("archive", "Archivo", "archive"),
        ] {
            if !allowed(k) {
                continue;
            }
            h += &format!(
                "<a href='{BASE}?view={k}{}' {}>{}{n}</a>",
                self.view.keep(),
                if self.view.view == k {
                    "aria-current=page"
                } else {
                    ""
                },
                ui::icon(glyph)
            )
        }
        h + "</div>"
    }
    /// Cuántos hay activos, vencidos, urgentes y terminados.
    fn figures(&self) -> String {
        let count = |test: &dyn Fn(&Item) -> bool| {
            self.all.iter().filter(|r| !r.p.archived && test(r)).count()
        };
        let one = |n: usize, one: &str, many: &str, class: &str| {
            format!(
                "<span{class}><b>{n}</b> {}</span>",
                import::wizard::noun(n, one, many)
            )
        };
        let late = count(&|r| r.late(&self.day));
        format!(
            "<div class=kbar><div class=ksummary>{}{}{}{}</div>",
            one(count(&|r| r.p.phase != 3), "activo", "activos", ""),
            one(
                late,
                "vencido",
                "vencidos",
                if late > 0 { " class=klate" } else { "" }
            ),
            one(
                count(&|r| r.p.priority == 3 && r.p.phase != 3),
                "urgente",
                "urgentes",
                ""
            ),
            one(count(&|r| r.p.phase == 3), "terminado", "terminados", "")
        )
    }
    fn filters(&self) -> String {
        let view = self.view;
        let mut h = format!(
            "<form class=kfilters action='{BASE}'><input type=hidden name=view value='{}'><input type=hidden name=month value='{}'><input type=search aria-label='Buscar proyectos' placeholder='Proyecto, cliente, etiqueta…' name=q value='{}'><select aria-label='Filtrar proyectos' name=filter>",
            esc(&view.view),
            esc(&view.month),
            esc(&view.q)
        );
        for (k, l) in [
            ("", "Todos"),
            ("mine", "Mis proyectos"),
            ("late", "Vencidos"),
            ("urgent", "Urgentes"),
            ("active", "En progreso"),
            ("nodate", "Sin entrega"),
        ] {
            h += &option(k, l, view.filter == k)
        }
        h + "</select><button>Filtrar</button></form></div>"
    }
    /// Los proyectos que cumplen la búsqueda y el filtro.
    fn rows(&self) -> Vec<&Item<'_>> {
        let q = search::Query::new(&self.view.q);
        self.all
            .iter()
            .filter(|r| r.p.archived == self.archive() && r.matches(&q) && self.passes(r))
            .collect()
    }
    fn passes(&self, r: &Item) -> bool {
        match self.view.filter.as_str() {
            "mine" => r.person() == team::login(),
            "late" => r.late(&self.day),
            "urgent" => r.p.priority == 3 && r.p.phase != 3,
            "active" => r.p.phase != 3,
            "nodate" => r.p.due.is_empty(),
            _ => true,
        }
    }
    fn nothing(&self) -> String {
        if self.archive() {
            "<p>No hay proyectos archivados con estos filtros.</p>".to_owned()
        } else if self.all.is_empty() {
            format!(
                "<article>{}</article>",
                ui::empty(
                    "folder-kanban",
                    "Todavía no hay proyectos",
                    "Crea tu primer proyecto o acepta un presupuesto para añadirlo al tablero.",
                    if team::can(M::Proyectos, A::Crear) {
                        "<a class='btn primary' href='/crm/proyectos?open=new'>Nuevo proyecto</a>"
                    } else {
                        ""
                    }
                )
            )
        } else {
            "<p>Sin coincidencias. <a href='/crm/proyectos'>Restablecer filtros</a></p>".to_owned()
        }
    }
    /// Una columna por fase, con sus tarjetas.
    fn lanes(&self, rows: &[&Item]) -> String {
        let cols = self.cols;
        let mut h = String::from("<div class=kboard>");
        let view = self.view;
        let part = web::Sections {
            g: view.g,
            p: view.p,
            q: view.q.clone(),
            ver: view.ver.clone(),
        };
        let keep = format!(
            "&amp;view={}&amp;filter={}",
            esc(&view.view),
            esc(&view.filter)
        );
        for i in order(cols.len()) {
            let mut set: Vec<_> = rows.iter().filter(|r| r.p.phase == i).collect();
            if i == 3 {
                // De lo terminado interesa lo último.
                set.sort_by(|a, b| b.p.due.cmp(&a.p.due))
            }
            let at = set.iter().position(|r| r.key == view.ver);
            let (skip, take, nav) = part.window_at(i, set.len(), "proyectos", &keep, at);
            h += &format!(
                "<section class=klane id=grupo-{i} data-phase={i}><h2><i></i>{}<span>{}</span></h2>{nav}",
                esc(&cols[i]),
                set.len()
            );
            for r in set.iter().skip(skip).take(take) {
                h += &card(r, cols, &self.day)
            }
            if set.is_empty() {
                h += "<div class=kempty>Sin proyectos</div>"
            }
            h += "</section>"
        }
        h + "</div>"
    }
    /// Ayuda del tablero y nombres de las columnas, para quien puede cambiarlos.
    fn settings(&self) -> String {
        let mut h = String::new();
        if !self.archive() && self.all.iter().any(|r| r.reach(A::Editar)) {
            h += "<small class=khelp>Arrastra una tarjeta por su asa o elige una columna y pulsa la flecha. Para terminar un proyecto, completa todas sus tareas.</small>"
        }
        if team::can(M::Tablero, A::Configurar) {
            h += &format!(
                "<details class=kconfig><summary>Personalizar columnas</summary><p>Una por línea. Las cuatro primeras corresponden a pendiente, en curso, revisión y terminado. Añade hasta tres etapas extra antes del cierre. Solo puedes retirar etapas extra vacías desde el final.</p><form method=post action='{BASE}'><input type=hidden name=op value={}><label class=wide>Nombres de columnas<textarea name=labels rows=7 required>{}</textarea></label><button>Guardar columnas</button></form></details>",
                ProjectOp::Columns,
                esc(&self.cols.join("\n"))
            )
        }
        h
    }
}
impl Item<'_> {
    /// ¿Está lo buscado en el título, el cliente, la clave, la etiqueta o el responsable?
    fn matches(&self, q: &search::Query) -> bool {
        let who = person(self);
        q.finds(&[
            self.title,
            self.customer(),
            self.key,
            &self.p.tag,
            who.as_str(),
            self.client.map_or("", |c| c.name.as_str()),
        ])
    }
}
fn card(r: &Item, cols: &[String], today: &str) -> String {
    let p = r.p;
    let key = esc(r.key);
    let due = if p.due.is_empty() {
        "Sin fecha".into()
    } else if p.due == today {
        "Hoy".into()
    } else {
        ui::date(&p.due)
    };
    let who = esc(&person(r));
    let moves = !p.archived && r.reach(A::Editar);
    let mut h = format!(
        "<article class=kcard id='{key}'><div class=kmeta><span class='kp p{}'>{}</span>{}</div><a class=ktitle href='{BASE}?open={key}'><small>{}</small><b>{}</b></a>",
        p.priority,
        PRIORITY[p.priority],
        if moves {
            format!(
                "<span class=kgrip title='Arrastrar tarjeta' aria-hidden=true>{}</span>",
                ui::icon("grip-vertical")
            )
        } else {
            String::new()
        },
        esc(r.customer()),
        esc(r.title)
    );
    if !p.tag.is_empty() {
        h += &format!("<span class=ktag>{}</span>", esc(&p.tag))
    }
    h += &format!(
        "{}<div class=kmeta><small title='{who}'>{}{who}</small><small class='{}'>{}{}{due}</small></div>",
        progress(p),
        ui::icon("user"),
        if r.late(today) { "klate" } else { "" },
        ui::icon("calendar"),
        if r.late(today) { "Vencido · " } else { "" }
    );
    if moves {
        h += &format!(
            "<form class=kmove method=post action='{BASE}'><input type=hidden name=op value={}><input type=hidden name=key value='{key}'><input type=hidden name=rev value={}><select aria-label='Mover proyecto' name=phase>{}</select><button aria-label='Confirmar movimiento'>{}</button></form>",
            ProjectOp::Move,
            p.log.len(),
            phases(cols, p),
            ui::icon("arrow-right")
        )
    }
    h + "</article>"
}
