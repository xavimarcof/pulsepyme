//! Registro de actividad: búsqueda, comprobación de la cadena y descarga en CSV.
use super::*;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Log {
    q: String,
    origen: String,
    pagina: usize,
    verificar: String,
    formato: String,
}
impl Log {
    /// ¿Cumple un apunte los filtros?
    fn picks(&self) -> impl Fn(&org::Event) -> bool {
        let q = search::Query::new(&self.q);
        move |e: &org::Event| {
            (self.origen.is_empty() || e.origin.text() == self.origen)
                && (q.is_empty()
                    || q.finds(&[
                        &e.actor,
                        &org::name_of(&e.actor),
                        org::action_label(&e.action),
                        &e.target,
                        &e.before,
                        &e.after,
                        &e.result,
                    ]))
        }
    }
    /// Los filtros, para mantenerlos al pasar de página o al descargar.
    fn query(&self) -> String {
        format!("q={}&origen={}", pct(&self.q), pct(&self.origen))
    }
}
/// Apuntes por página.
const SIZE: usize = 50;
pub async fn audit(State(db): State<Db>, Query(f): Query<Log>) -> Result<Response, StatusCode> {
    team::need(M::Auditoria, A::Ver)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    if f.formato == "csv" {
        return csv(&db, &g, &f);
    }
    let rows = org::events(&db, f.pagina * SIZE, SIZE + 1, f.picks());
    let mut body = String::new();
    if f.verificar == "1" {
        body += &integrity(&db)
    }
    body += &toolbar(&g, &f);
    body += &if rows.is_empty() {
        format!(
            "<article>{}</article>",
            ui::empty(
                "scroll-text",
                "Sin apuntes",
                "No hay actividad que coincida con la búsqueda.",
                ""
            )
        )
    } else {
        table(&rows) + &pager(&f, rows.len() > SIZE)
    };
    body += "<small>El registro solo se puede añadir: no hay forma de editarlo ni de borrarlo desde el CRM, y cada apunte lleva la huella del anterior. Nunca guarda contraseñas, códigos ni enlaces de invitación.</small>";
    Ok(page(
        "/registro",
        "Registro de actividad",
        "Quién hizo qué, cuándo, sobre quién y desde dónde.",
        "",
        &body,
    )
    .into_response())
}
/// Todos los apuntes que cumplen los filtros, del más antiguo al más reciente.
fn csv(db: &Database, g: &Grant, f: &Log) -> Result<Response, StatusCode> {
    if !g.can(M::Auditoria, A::Exportar) || g.preview.is_some() {
        return Err(StatusCode::FORBIDDEN);
    }
    let cell = |v: &str| {
        // Las celdas que empiezan por un signo de fórmula se neutralizan.
        let v = if v.starts_with(['=', '+', '-', '@']) {
            format!("'{v}")
        } else {
            v.to_owned()
        };
        format!("\"{}\"", v.replace('"', "\"\""))
    };
    let mut csv = String::from(
        "\u{feff}Fecha;Responsable;Origen;Acción;Afectado;Antes;Después;Resultado;Número\r\n",
    );
    for e in org::events(db, 0, 20000, f.picks()).iter().rev() {
        csv += &format!(
            "{};{};{};{};{};{};{};{};{}\r\n",
            cell(&when(e.at)),
            cell(&e.actor),
            cell(e.origin.text()),
            cell(org::action_label(&e.action)),
            cell(&e.target),
            cell(&e.before),
            cell(&e.after),
            cell(&e.result),
            e.seq
        );
    }
    org::record(
        db,
        &g.login,
        Origin::Interface,
        org::Draft::new(Action::LogExport, "Registro de actividad"),
    );
    Ok((
        [
            ("content-type", "text/csv; charset=utf-8"),
            (
                "content-disposition",
                "attachment; filename=\"registro-de-actividad.csv\"",
            ),
        ],
        csv,
    )
        .into_response())
}
/// Resultado de recorrer la cadena de huellas.
fn integrity(db: &Database) -> String {
    match org::verify(db) {
        Ok((n, None)) => format!(
            "<div class='note ok' role=status>{}<div><p>Registro íntegro: {} sin alteraciones.</p></div></div>",
            ui::icon("circle-check"),
            import::wizard::plural(n as usize, "apunte encadenado", "apuntes encadenados")
        ),
        Ok((_, Some(seq))) => format!(
            "<div class='note bad' role=alert>{}<div><p>La cadena se rompe en el apunte {seq}: alguien ha modificado o borrado datos fuera del CRM.</p></div></div>",
            ui::icon("circle-alert")
        ),
        Err(_) => String::new(),
    }
}
fn toolbar(g: &Grant, f: &Log) -> String {
    format!(
        "<div class='toolbar multi'><form action='{BASE}/registro' role=search><input type=search name=q value='{}' placeholder='Persona, acción o detalle' aria-label='Buscar en el registro' maxlength=80><select name=origen aria-label='Origen'>{}{}</select><button>Filtrar</button></form><a class=btn href='{BASE}/registro?verificar=1'>{}Comprobar integridad</a>{}</div>",
        esc(&f.q),
        option("", "Cualquier origen", f.origen.is_empty()),
        Origin::ALL
            .iter()
            .map(|o| option(o, o.label(), f.origen == o.text()))
            .collect::<String>(),
        ui::icon("shield-check"),
        if g.can(M::Auditoria, A::Exportar) {
            format!(
                "<a class=btn href='{BASE}/registro?formato=csv&{}'>{}Descargar CSV</a>",
                f.query(),
                ui::icon("download")
            )
        } else {
            String::new()
        }
    )
}
fn table(rows: &[org::Event]) -> String {
    let mut s = String::from(
        "<div class=tblwrap tabindex=0 role=region aria-label='Movimientos del registro'><table class='cards log'><thead><tr><th>Fecha y hora<th>Responsable<th>Acción<th>Afectado<th>Antes<th>Después<th>Resultado<th>Origen</thead><tbody>",
    );
    for e in rows.iter().take(SIZE) {
        let (tone, origin) = match e.origin {
            Origin::Ai => ("ai", "IA"),
            Origin::Mcp => ("info", "Conector"),
            Origin::Automation => ("warn", "Automatización"),
            Origin::System => ("warn", "Sistema"),
            Origin::Interface | Origin::Other(_) => ("", "Interfaz"),
        };
        s += &format!(
            "<tr><td>{}<td data-l='Responsable'>{}<td data-l='Acción'><b>{}</b><td data-l='Afectado'>{}<td data-l='Antes'>{}<td data-l='Después'>{}<td data-l='Resultado'>{}<td data-l='Origen'>{}",
            when(e.at),
            esc(&org::name_of(&e.actor)),
            org::action_label(&e.action),
            esc(&e.target),
            esc(if e.before.is_empty() {
                "—"
            } else {
                &e.before
            }),
            esc(if e.after.is_empty() { "—" } else { &e.after }),
            ui::badge(if e.done() { "ok" } else { "danger" }, &esc(&e.result)),
            ui::badge(tone, origin)
        );
    }
    s + "</tbody></table></div>"
}
fn pager(f: &Log, more: bool) -> String {
    let link = |on: bool, page: usize, label: &str| {
        if on {
            format!(
                "<a class=btn href='{BASE}/registro?{}&pagina={page}'>{label}</a>",
                f.query()
            )
        } else {
            "<span></span>".into()
        }
    };
    format!(
        "<div class=pager>{}<span>Página {}</span>{}</div>",
        link(f.pagina > 0, f.pagina.wrapping_sub(1), "Más recientes"),
        f.pagina + 1,
        link(more, f.pagina + 1, "Más antiguos")
    )
}
