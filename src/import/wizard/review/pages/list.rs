//! La página de revisión: cifras, avisos, criterios de duplicados y lista de filas.
use super::row::card;
use super::*;

/// Filas que se enseñan en cada página de la revisión.
const PAGE: usize = 25;

/// Página de revisión que se está pintando.
pub(super) struct Listing<'a> {
    pub d: &'a Draft,
    pub c: &'a Counts,
    pub base: String,
    pub filter: Group,
    pub page: usize,
}
impl Listing<'_> {
    pub fn body(&self) -> String {
        let (list, pager) = self.rows();
        format!(
            "{}{}{}<article class=rvlist>{}{list}</article>{pager}{}{}",
            self.figures(),
            self.doubts(),
            self.tabs(),
            self.bulk(),
            self.options(),
            self.next(),
        )
    }
    /// Los grupos en los que se reparten las filas. Cada una está en uno solo, y aquí, en las pestañas y en
    /// el resumen se llaman y se cuentan igual.
    fn groups(&self) -> [(Group, &'static str, usize); 6] {
        let c = self.c;
        [
            (Group::Undecided, "Por decidir", c.review),
            (Group::Failed, "Con errores", c.errors),
            (Group::New, "Nuevos", c.new),
            (Group::Updated, "Se actualizarán", c.update),
            (Group::Duplicate, "Duplicados", c.dup),
            (Group::Excluded, "Excluidas", c.excluded + c.ignored),
        ]
    }
    fn figures(&self) -> String {
        let mut s = format!(
            "<div class=stats><div>Filas detectadas<strong>{}</strong></div>",
            thousands(self.c.rows)
        );
        for (group, label, count) in self.groups() {
            let alert = group == Group::Failed && count > 0;
            s += &format!(
                "<div{}>{label}<strong>{}</strong></div>",
                if alert { " class=alert" } else { "" },
                thousands(count)
            )
        }
        s + "</div>"
    }
    /// Lo que conviene comprobar antes de seguir: fechas y números que se leen de dos formas,
    /// filas que no cuentan y clientes que faltan.
    fn doubts(&self) -> String {
        let (c, base) = (self.c, &self.base);
        let mut notes = self.dates();
        if c.ambiguous_numbers > 0 {
            notes += &note(
                "warn",
                &format!(
                    "<p>{} con un importe que se puede leer de dos formas (por ejemplo 1.234). Indica qué formato usa tu archivo.</p><form method=post action='{base}/revisar' class=inline><input type=hidden name=op value={}><button name=valor value={}>1.234 es mil doscientos treinta y cuatro</button><button name=valor value={}>1.234 es uno coma dos tres cuatro</button></form>",
                    plural(c.ambiguous_numbers, "fila", "filas"),
                    ReviewOp::Numbers,
                    Numbers::Spanish.slug(),
                    Numbers::English.slug()
                ),
            )
        }
        if c.blank > 0 || c.ignored > 0 {
            let mut text = String::new();
            if c.blank > 0 {
                text += &plural(
                    c.blank,
                    "fila vacía no se cuenta. ",
                    "filas vacías no se cuentan. ",
                )
            }
            if c.ignored > 0 {
                text += &plural(
                    c.ignored,
                    "fila de ejemplo o de totales no se importa: está en «Excluidas».",
                    "filas de ejemplo o de totales no se importan: están en «Excluidas».",
                )
            }
            notes += &format!("<p class=fine>{text}</p>")
        }
        if c.missing_clients > 0 && !self.d.policy.new_clients() && self.d.kind != Kind::Invoices {
            let how = if import::stage_may(Stage::Client) {
                "Puedes crearlas automáticamente marcando «Crear las fichas de los clientes que falten» en las opciones, o importar antes tus clientes."
            } else {
                "Corrige el nombre o pide a tu responsable que las dé de alta."
            };
            notes += &note(
                "warn",
                &format!(
                    "<p>{} a clientes que no tienen ficha en el CRM. {how}</p>",
                    plural(
                        c.missing_clients,
                        "fila hace referencia",
                        "filas hacen referencia"
                    )
                ),
            )
        }
        notes
    }
    /// Cómo se leen las fechas, si admiten dudas o si se ha elegido a mano.
    fn dates(&self) -> String {
        let (d, n, base) = (self.d, self.c.ambiguous_dates, &self.base);
        let order = |month_first: bool| {
            if month_first {
                "mes/día/año"
            } else {
                "día/mes/año"
            }
        };
        if n > 0 {
            let month_first = d.used.1 == Dates::MonthFirst;
            return note(
                "warn",
                &format!(
                    "<p>{} que se puede leer de dos formas (por ejemplo 03/04/2026). Las hemos leído como <b>{}</b>. Si tu archivo usa {}, cámbialo.</p><form method=post action='{base}/revisar' class=inline><input type=hidden name=op value={}><button name=valor value={}>Es día/mes/año</button><button name=valor value={}>Es mes/día/año</button></form>",
                    if n == 1 {
                        "Hay 1 fila con una fecha".to_owned()
                    } else {
                        format!("Hay {} filas con fechas", thousands(n))
                    },
                    order(month_first),
                    order(!month_first),
                    ReviewOp::Dates,
                    Dates::DayFirst.slug(),
                    Dates::MonthFirst.slug(),
                ),
            );
        }
        if d.dates == Dates::Auto {
            return String::new();
        }
        let month_first = d.dates == Dates::MonthFirst;
        note(
            "info",
            &format!(
                "<p>Las fechas del archivo se leen como <b>{}</b>, tal como has indicado.</p><form method=post action='{base}/revisar' class=inline><input type=hidden name=op value={}><button name=valor value={}>Cambiar a {}</button></form>",
                order(month_first),
                ReviewOp::Dates,
                if month_first {
                    Dates::DayFirst
                } else {
                    Dates::MonthFirst
                }
                .slug(),
                order(!month_first),
            ),
        )
    }
    /// Criterios de duplicados y de tolerancia, detrás de las filas. Se enseñan abiertos si afectan a alguna y no
    /// queda ninguna por decidir ni por corregir, que es lo primero.
    fn options(&self) -> String {
        let (p, kind, base) = (&self.d.policy, self.d.kind, &self.base);
        let wide = |name: &str, on: bool, label: &str| {
            check(name, "1", on, label).replace("<label>", "<label class=wide>")
        };
        let choices = |list: &[Action], current: Action| -> String {
            list.iter()
                .map(|a| option(a.slug(), a.label(), *a == current))
                .collect()
        };
        let mut opts = format!(
            "<form method=post action='{base}/revisar'><input type=hidden name=op value={}>",
            ReviewOp::Options
        );
        if kind != Kind::Projects {
            opts += &format!(
                "<label>Si el registro ya existe en el CRM<select name=dup>{}</select></label>",
                choices(
                    &[Action::Skip, Action::Fill, Action::Update, Action::Review],
                    p.dup
                )
            )
        }
        opts += &format!(
            "<label>Si solo se parece (teléfono, nombre o ID externo)<select name=weak>{}</select></label>",
            choices(&[Action::Review, Action::Skip, Action::Create], p.weak)
        );
        if self.d.mapping.contains(&Some("id_externo")) || p.own_ids {
            opts += &wide(
                "own_ids",
                p.own_ids,
                "Cada registro tiene su propio ID externo: si la fila lleva el de uno que ya está en el CRM, es ese, aunque lo demás haya cambiado. No puede ser el número de línea ni cambiar de un archivo a otro.",
            )
        }
        if !updatable(kind).is_empty() {
            opts += "<fieldset class='wide chk'><legend>Campos que se pueden actualizar</legend><small>Solo se usan con «Actualizar los campos seleccionados». Un valor vacío del archivo nunca borra un dato del CRM salvo que marques la casilla de abajo.</small>";
            for (key, label) in updatable(kind).iter().filter(|u| u.0 != "ext") {
                opts += &check("u", key, p.update.iter().any(|u| u == key), label)
            }
            opts += "</fieldset>";
            opts += &wide(
                "clear",
                p.clear,
                "Vaciar en el CRM los campos seleccionados que lleguen vacíos en el archivo (confirmación expresa).",
            )
        }
        opts += &wide(
            "lenient",
            p.lenient,
            "Importar también las filas con un dato opcional incorrecto, dejando ese dato vacío. El valor original queda en el informe de la importación.",
        );
        if kind != Kind::Clients && kind != Kind::Products && import::stage_may(Stage::Client) {
            opts += &wide(
                "create_clients",
                p.create_clients,
                "Crear las fichas de los clientes que falten en el CRM.",
            )
        }
        if kind == Kind::Deals {
            opts += &wide(
                "move_stage",
                p.move_stage,
                "Ajustar la fase del contacto según sus oportunidades (un lead con una oportunidad abierta pasa a «Oportunidad»).",
            )
        }
        if kind == Kind::Products {
            let rates: String = [21, 10, 4, 0]
                .iter()
                .map(|r| option(&r.to_string(), &format!("{r} %"), p.default_rate == *r))
                .collect();
            opts += &format!(
                "<label>IVA de los productos nuevos si la fila no lo indica<select name=rate>{rates}</select></label>"
            )
        }
        opts += "<div class=acts><button>Aplicar y volver a comprobar</button></div></form>";
        let c = self.c;
        let open =
            c.review + c.errors == 0 && (c.dup + c.update + c.missing_clients + c.lenient) > 0;
        format!(
            "<article id=opciones><details{}><summary>Duplicados y opciones de importación</summary><p>Nunca se fusionan registros por tener un nombre parecido, ni solo por llevar el mismo ID externo: esas coincidencias las decides tú.</p>{opts}</details></article>",
            if open { " open" } else { "" }
        )
    }
    fn tabs(&self) -> String {
        let c = self.c;
        let tabs: String = std::iter::once((Group::All, "Todas", c.rows))
            .chain(self.groups())
            .chain([(Group::Warned, "Con avisos", c.warnings)])
            .map(|(group, label, count)| {
                format!(
                    "<a href='{}/revisar{}'{}>{label} <b>{}</b></a>",
                    self.base,
                    if group == Group::All {
                        String::new()
                    } else {
                        format!("?f={group}")
                    },
                    if group == self.filter {
                        " aria-current=page"
                    } else {
                        ""
                    },
                    thousands(count)
                )
            })
            .collect();
        let hint = if c.dup + c.update + c.review > 0 {
            "<p class=fine>Hay registros que ya están en el CRM. <a href='#opciones'>Cambiar qué se hace con ellos</a></p>"
        } else {
            ""
        };
        format!("<nav class=tabs aria-label='Filtrar filas'>{tabs}</nav>{hint}")
    }
    /// Filas de la página y controles para pasar a la anterior o a la siguiente.
    fn rows(&self) -> (String, String) {
        let (d, base, filter, page) = (self.d, &self.base, self.filter, self.page);
        let path = d.dir.join(format!("revision-{}.jsonl", d.ready));
        // Primero las que esperan a la persona; dentro de cada grupo, en el orden del archivo.
        let first = [Group::Undecided, Group::Failed, Group::Settled];
        let waiting = filter == Group::All && self.c.review + self.c.errors > 0;
        let (mut rows, mut matched) = (vec![], 0);
        let only = [filter];
        for group in if waiting { &first[..] } else { &only[..] } {
            let skip = ((page - 1) * PAGE).saturating_sub(matched);
            let (more, n) =
                analysis::page(&path, *group, skip, PAGE - rows.len()).unwrap_or_default();
            rows.extend(more);
            matched += n
        }
        let back = format!("{base}/revisar?f={filter}&p={page}");
        let list = if rows.is_empty() {
            ui::empty(
                "circle-check",
                "Ninguna fila en este grupo",
                "Cambia de pestaña para ver el resto de filas.",
                "",
            )
        } else {
            rows.iter().map(|r| card(d, r, &back)).collect()
        };
        let pages = matched.div_ceil(PAGE).max(1);
        if pages == 1 {
            return (list, String::new());
        }
        let link = |n: usize, label: &str, on: bool| {
            if on {
                format!("<a class=btn href='{base}/revisar?f={filter}&p={n}'>{label}</a>")
            } else {
                format!("<span class=btn aria-disabled=true>{label}</span>")
            }
        };
        let pager = format!(
            "<nav class=pager aria-label='Páginas'>{}<span>Página {} de {} · {}</span>{}</nav>",
            link(page.saturating_sub(1), "Anterior", page > 1),
            thousands(page),
            thousands(pages),
            plural(matched, "fila", "filas"),
            link(page + 1, "Siguiente", page < pages)
        );
        (list, pager)
    }
    /// Lo que se puede hacer de una vez con las filas de este grupo.
    fn bulk(&self) -> String {
        let similar = self.c.review > 1 && self.d.policy.weak == Action::Review;
        if similar && matches!(self.filter, Group::All | Group::Undecided) {
            return format!(
                "<form method=post action='{}/revisar' class=inline><input type=hidden name=op value={}><p class=fine>Las que solo se parecen a un registro puedes decidirlas una a una o todas a la vez:</p><button name=act value={}>Crear todas como nuevas</button><button name=act value={}>No importar ninguna</button></form>",
                self.base,
                ReviewOp::Similar,
                Action::Create.slug(),
                Action::Skip.slug()
            );
        }
        if self.filter != Group::Failed || self.c.errors == 0 {
            return String::new();
        }
        format!(
            "<form method=post action='{}/revisar' class=inline><input type=hidden name=op value={}><button>Excluir las {} con errores</button></form>",
            self.base,
            ReviewOp::ExcludeFailed,
            plural(self.c.errors, "fila", "filas")
        )
    }
    /// Qué filas entran si se continúa ahora y cuáles no, con las mismas cuentas que arriba.
    fn forecast(&self) -> String {
        let c = self.c;
        let one = |n: usize, one: &str, many: &str| (n > 0).then(|| plural(n, one, many));
        let list = |parts: Vec<Option<String>>| {
            let mut parts: Vec<String> = parts.into_iter().flatten().collect();
            match parts.pop() {
                Some(last) if !parts.is_empty() => format!("{} y {last}", parts.join(", ")),
                last => last.unwrap_or_default(),
            }
        };
        let enter = list(vec![
            one(c.new, "fila nueva", "filas nuevas"),
            one(
                c.update,
                "fila que actualiza un registro",
                "filas que actualizan registros",
            ),
        ]);
        let stay = list(vec![
            one(c.review, "por decidir", "por decidir"),
            one(c.errors, "con errores", "con errores"),
            one(c.dup, "duplicada", "duplicadas"),
            one(c.excluded + c.ignored, "excluida", "excluidas"),
        ]);
        let left = c.review + c.errors + c.dup + c.excluded + c.ignored;
        format!(
            "<p>Si continúas ahora, {} {enter}.{}{}</p>",
            noun(c.new + c.update, "se importará", "se importarán"),
            if left == 0 {
                String::new()
            } else {
                format!(
                    " {}: {stay}.",
                    plural(left, "fila se quedará fuera", "filas se quedarán fuera")
                )
            },
            if c.errors + c.review > 0 {
                " Puedes decidirlas o corregirlas antes; si no, quedarán anotadas en el informe final."
            } else {
                ""
            }
        )
    }
    /// Qué pasará al continuar, y el botón para hacerlo si hay algo que importar.
    fn next(&self) -> String {
        let (c, base) = (self.c, &self.base);
        let ready = c.importable();
        let summary = if !c.over.is_empty() {
            note(
                "bad",
                &format!(
                    "<p><b>Este archivo no cabe en el CRM.</b> {}</p>",
                    esc(&c.over)
                ),
            )
        } else if !ready {
            note(
                "warn",
                "<p>Ahora mismo no hay nada que importar: todas las filas están duplicadas, excluidas o tienen errores. Corrige alguna fila o cambia las opciones de duplicados.</p>",
            )
        } else {
            note(
                if c.errors + c.review > 0 {
                    "info"
                } else {
                    "ok"
                },
                &self.forecast(),
            )
        };
        let go = if ready {
            format!(
                "<a class='btn primary' href='{base}/confirmar'>Continuar {}</a>",
                ui::icon("arrow-right")
            )
        } else {
            "<span class='btn primary' aria-disabled=true>Continuar</span>".to_owned()
        };
        format!(
            "{summary}<div class='acts end'><a class=btn href='{base}/columnas'>{}Columnas</a>{go}</div>",
            ui::icon("arrow-left"),
        )
    }
}
