//! Página de opciones de exportación y descarga del archivo.
use super::*;
use crate::import::wizard::{BASE, forbidden, note, sorry, thousands};
use web::{esc, page};

/// Página de opciones de exportación.
pub async fn form(State(db): State<Db>, Query(q): Query<Params>) -> Response {
    let Some(kind) = set(What::parse(val(&q, "tipo"))).filter(|k| may(k)) else {
        return Redirect::to(BASE).into_response();
    };
    let Ok(mut data) = gather(&db, kind.what) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let total = data.recs.len();
    let pickers = pickers(&data, &q);
    narrow(&mut data, &q, false);
    let mut s = heading(kind) + &tabs(kind);
    s += &format!(
        "<form method=get action='{BASE}/exportar' class=expform><input type=hidden name=tipo value='{}'>",
        kind.what
    );
    s += "<article class=wide><h2>1 · Qué registros</h2>";
    s += &filters(kind, &q, &pickers);
    s += &matching(data.recs.len(), total);
    s += &records(&data, &vals(&q, "id"));
    s += "</article>";
    s += &columns(&data, &vals(&q, "col"));
    s += &formats(kind, data.recs.is_empty());
    s += "</form>";
    if kind.what == What::Invoices {
        s += &note(
            "info",
            "<p>La exportación contable de siempre sigue disponible en <a href='/crm/facturas.csv'>Facturación y cobros → Exportar CSV</a>, con el mismo formato.</p>",
        )
    }
    Html(page(&s)).into_response()
}
fn heading(kind: &Set) -> String {
    format!(
        "{}{}",
        ui::back(
            BASE,
            if team::can(perms::M::Datos, perms::A::Importar) {
                "Importar y exportar"
            } else {
                "Exportar datos"
            }
        ),
        ui::header(
            "Exportar",
            kind.label,
            &format!(
                "{}. Solo se incluyen los datos a los que tu cuenta tiene acceso.",
                kind.hint
            ),
            ""
        )
    )
}
/// Una pestaña por cada tipo de datos que la persona puede exportar.
fn tabs(kind: &Set) -> String {
    let mut s = String::from("<nav class=tabs aria-label='Qué exportar'>");
    for k in KINDS.iter().filter(|k| may(k)) {
        s += &format!(
            "<a href='{BASE}/exportar?tipo={}'{}>{}</a>",
            k.what,
            if k.what == kind.what {
                " aria-current=page"
            } else {
                ""
            },
            k.label
        )
    }
    s + "</nav>"
}
/// El nombre de quien lleva algo, tal como se elige en el filtro.
fn whose(login: &str) -> String {
    if login.is_empty() || login == NOBODY {
        "Sin responsable".into()
    } else {
        org::name_of(login)
    }
}
/// «Responsable» y «Estado», con lo que hay de verdad en los datos y cuántos registros lleva cada uno.
fn pickers(data: &Data, q: &Params) -> String {
    let mut s = String::new();
    for (key, name, label) in [
        ("responsable", "quien", "Responsable"),
        ("estado", "estado", "Estado"),
    ] {
        let Some(known) = spread(data, key) else {
            continue;
        };
        let now = val(q, name);
        let mut options: Vec<(String, String, usize)> = known
            .into_iter()
            .filter(|(v, _)| key == "responsable" || !v.is_empty())
            .map(|(v, n)| match key {
                "responsable" if v.is_empty() => (NOBODY.to_owned(), whose(""), n),
                "responsable" => (v.clone(), whose(&v), n),
                _ => (v.clone(), v, n),
            })
            .collect();
        if !now.is_empty() && !options.iter().any(|o| o.0 == now) {
            let text = if key == "responsable" {
                whose(now)
            } else {
                now.to_owned()
            };
            options.push((now.to_owned(), text, 0))
        }
        // Con uno solo no hay nada que separar.
        if options.len() < 2 && now.is_empty() {
            continue;
        }
        options.sort_by_key(|o| (o.0 == NOBODY, search::fold(&o.1)));
        s += &format!("<label>{label}<select name={name}><option value=''>Todos</option>");
        for (value, text, n) in options {
            s += &format!(
                "<option value='{}'{}>{} ({n})</option>",
                esc(&value),
                if value == now { " selected" } else { "" },
                esc(&text)
            )
        }
        s += "</select></label>"
    }
    s
}
/// Lo que ha pedido alguien al asistente, listo para descargar. `query` es lo que da `wanted`.
pub fn card(db: &Database, query: &str) -> String {
    let q: Params = format!("/?{query}")
        .parse()
        .ok()
        .and_then(|uri| Query::try_from_uri(&uri).ok())
        .map(|Query(q)| q)
        .unwrap_or_default();
    let Some(kind) = set(What::parse(val(&q, "tipo"))).filter(|k| may(k)) else {
        return String::new();
    };
    let Ok(mut data) = gather(db, kind.what) else {
        return String::new();
    };
    narrow(&mut data, &q, true);
    let mut only = vec![];
    for (key, label) in [("quien", "Responsable"), ("estado", "Estado"), ("q", "Con")] {
        let v = val(&q, key);
        if !v.is_empty() {
            let v = if key == "quien" { whose(v) } else { v.into() };
            only.push(format!("{label}: <b>{}</b>", esc(&v)))
        }
    }
    for (key, label) in [("desde", "desde el"), ("hasta", "hasta el")] {
        let v = day(val(&q, key));
        if !v.is_empty() {
            only.push(format!("{} {label} <b>{}</b>", kind.date, ui::date(&v)))
        }
    }
    if only.is_empty() {
        only.push("Sin filtros: todo lo que puedes ver".into())
    }
    let href = esc(query);
    let count = plural(data.recs.len(), "registro", "registros");
    let get = if data.recs.is_empty() {
        String::new()
    } else {
        format!(
            "<a class='btn primary' href='{BASE}/exportar/archivo?{href}&amp;formato=xlsx'>{}Descargar Excel</a>",
            ui::icon("file-spreadsheet")
        )
    };
    format!(
        "<article class=review><small>{}Lo prepara el CRM</small><h2>{} · {count}</h2><p>{}</p><div class=acts>{get}<a class=btn href='{BASE}/exportar?{href}'>Cambiar filtros o columnas</a></div></article>",
        ui::icon("file-down"),
        kind.label,
        only.join(" · ")
    )
}
fn filters(kind: &Set, q: &Params, pickers: &str) -> String {
    format!(
        "<div class=fgrid><label>Buscar<input type=search name=q value='{}' maxlength=80 placeholder='Nombre, empresa, referencia…'></label>{pickers}{}</div>",
        esc(val(q, "q")),
        if kind.date.is_empty() {
            String::new()
        } else {
            format!(
                "<label>{} · desde<input type=date name=desde value='{}'></label><label>{} · hasta<input type=date name=hasta value='{}'></label>",
                kind.date,
                esc(&day(val(q, "desde"))),
                kind.date,
                esc(&day(val(q, "hasta")))
            )
        }
    )
}
/// Cuántos registros pasan el filtro.
fn matching(found: usize, total: usize) -> String {
    format!(
        "<p class=match>{} <b>{}</b>{}</p><div class=acts><button formaction='{BASE}/exportar'>{}Aplicar filtro</button></div>",
        ui::icon("list-filter"),
        plural(found, "registro coincide", "registros coinciden"),
        if found == total {
            String::new()
        } else {
            format!(" de {}", thousands(total))
        },
        ui::icon("refresh-cw"),
    )
}
/// Lista para elegir registros concretos.
fn records(data: &Data, chosen: &[&str]) -> String {
    if data.recs.is_empty() {
        return String::new();
    }
    const SHOW: usize = 200;
    let mut s = format!(
        "<details{}><summary>Elegir registros concretos</summary><p class=fine>Si no marcas ninguno se exportan todos los que coinciden con el filtro.{}</p><div class=picklist>",
        if chosen.is_empty() { "" } else { " open" },
        if data.recs.len() > SHOW {
            format!(" Se muestran los primeros {SHOW}: usa el buscador para acotar.")
        } else {
            String::new()
        }
    );
    for r in data.recs.iter().take(SHOW) {
        s += &format!(
            "<label><input type=checkbox name=id value='{}'{}>{}</label>",
            esc(&r.id),
            if chosen.contains(&r.id.as_str()) {
                " checked"
            } else {
                ""
            },
            esc(&r.label)
        )
    }
    s + "</div></details>"
}
fn columns(data: &Data, chosen: &[&str]) -> String {
    let mut s = String::from(
        "<article class=wide><h2>2 · Qué columnas</h2><p class=fine>Desmarca las que no necesites. Si no dejas ninguna marcada se exportan todas.</p><div class='picklist all'>",
    );
    for (key, label, _) in &data.cols {
        s += &format!(
            "<label><input type=checkbox name=col value='{key}'{}>{}</label>",
            if chosen.is_empty() || chosen.contains(key) {
                " checked"
            } else {
                ""
            },
            esc(label)
        )
    }
    s + "</div></article>"
}
fn formats(kind: &Set, empty: bool) -> String {
    format!(
        "<article class=wide><h2>3 · Formato</h2><div class=acts><button class=primary formaction='{BASE}/exportar/archivo' name=formato value=xlsx{dis}>{}Descargar Excel (XLSX)</button><button formaction='{BASE}/exportar/archivo' name=formato value=csv{dis}>{}Descargar CSV</button></div><p class=fine>El Excel lleva cabecera fija, filtros, importes y fechas con formato{}. El CSV usa punto y coma y se abre directamente en Excel.{}</p></article>",
        ui::icon("file-spreadsheet"),
        ui::icon("file-text"),
        if kind.totals {
            " y una fila de totales"
        } else {
            ""
        },
        if matches!(
            kind.what,
            What::Clients | What::Products | What::Deals | What::Projects | What::Past
        ) {
            " Puedes volver a importar este archivo más adelante: los registros que ya existan se reconocen y no se duplican."
        } else {
            ""
        },
        dis = if empty { " disabled" } else { "" },
    )
}
/// Descarga del archivo con las opciones elegidas.
pub async fn file(State(db): State<Db>, Query(q): Query<Params>) -> Response {
    let Some(kind) = set(What::parse(val(&q, "tipo"))) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !may(kind) || team::preview() {
        return forbidden();
    }
    match prepare(&db, kind, &q) {
        Ok(f) => crate::import::pages::download(&f.name, f.xlsx, f.body),
        Err(Failure::Unread) => sorry(
            StatusCode::INTERNAL_SERVER_ERROR,
            "No se ha podido preparar la exportación",
            "Inténtalo de nuevo dentro de un momento. No se ha modificado ningún dato.",
            "/crm/datos",
            "Volver",
        ),
        Err(Failure::Unwritten) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
