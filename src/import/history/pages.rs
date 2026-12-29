//! Portada de «Importar y exportar» e historial de importaciones. La ficha de cada importación, su
//! reversión y las facturas históricas van en los módulos.
use super::*;
use crate::import::export;
use crate::import::records::BatchState;
use crate::import::wizard::{self, BASE, note, plural, thousands};
use web::{esc, page};

mod batch;
mod past;
mod undo;
pub use batch::{batch, report_file};
pub use past::past_page;
pub use undo::{undo, undo_page};

impl BatchState {
    /// Etiqueta con el tono de su estado.
    fn badge(self) -> String {
        let tone = match self {
            BatchState::Done => "ok",
            BatchState::Undone => "",
            BatchState::PartlyUndone | BatchState::Other(_) => "warn",
        };
        ui::badge(tone, &web::esc(self.text()))
    }
}
fn table(list: &[Batch]) -> String {
    let mut s = String::from(
        "<div class=tblwrap tabindex=0 role=region aria-label='Importaciones'><table><thead><tr><th>Importación</th><th class=c-data>Tipo</th><th class=n>Procesadas</th><th class=n>Creados</th><th class=n>Modificados</th><th class=n>Errores</th><th>Estado</th><th>Informe</th></tr></thead><tbody>",
    );
    for b in list {
        let kind = kind_of(b).label();
        s += &format!(
            "<tr><td><a href='{BASE}/lote/{}'>N.º {} · {}</a><small>{} · {}</small><small class=fold-in>{kind}</small></td><td class=c-data data-l='Tipo'>{kind}</td><td class=n data-l='Procesadas'>{}</td><td class=n data-l='Creados'>{}</td><td class=n data-l='Modificados'>{}</td><td class=n data-l='Errores'>{}</td><td data-l='Estado'>{}</td><td data-l='Informe'><span class=links><a class=link href='{BASE}/lote/{}/informe.xlsx'>Excel</a><a class=link href='{BASE}/lote/{}/informe.csv'>CSV</a></span></td></tr>",
            b.id,
            b.id,
            esc(&b.file),
            ui::moment(&b.at),
            esc(&b.by),
            thousands(b.rows),
            thousands(b.created),
            thousands(b.updated),
            thousands(b.errors),
            b.state.badge(),
            b.id,
            b.id,
        )
    }
    s + "</tbody></table></div>"
}
/// Portada: importar, exportar, plantillas e historial reciente.
pub async fn hub(State(db): State<Db>) -> Response {
    let owner = team::can(M::Datos, A::Importar);
    let mut s = ui::header(
        "Configuración",
        if owner {
            "Importar y exportar"
        } else {
            "Exportar datos"
        },
        if owner {
            "Trae tus datos desde Excel o CSV con un asistente guiado y llévate una copia en Excel cuando la necesites."
        } else {
            "Descarga en Excel o CSV los datos a los que tienes acceso."
        },
        "",
    );
    if owner {
        s += &open_drafts();
        s += &format!("<h2>Importar</h2>{}", wizard::kinds())
    }
    s += &ejemplo::tile();
    s += &exports();
    if owner && team::can(M::Datos, A::Ver) {
        s += &templates();
        s += &recent(&db);
        s += &presets(&db);
        s += &note(
            "info",
            &format!(
                "<p><b>Límites y seguridad.</b> Archivos de hasta {} MB, {} filas y {} columnas. Se procesan solo en este servidor, sin ejecutar fórmulas, macros ni enlaces, y los archivos temporales se borran al terminar. Solo importan los perfiles con permiso de importación.</p>",
                wizard::MAX_FILE / 1048576,
                thousands(wizard::MAX_ROWS),
                wizard::MAX_COLS
            ),
        );
    }
    Html(page(&s)).into_response()
}
fn tile(href: &str, icon: &str, label: &str, hint: &str) -> String {
    format!(
        "<a href='{href}'>{}<b>{label}</b><small>{hint}</small></a>",
        ui::icon(icon)
    )
}
fn open_drafts() -> String {
    let drafts = wizard::open_drafts();
    if drafts.is_empty() {
        return String::new();
    }
    let mut s = String::from("<article><h2>Importaciones a medias</h2>");
    for (id, kind, file, step) in drafts {
        s += &format!(
            "<div class=row><div><b>{}</b><small>{} · sin guardar todavía</small></div><form method=post action='{BASE}/i/{id}/cancelar'><a class='btn sm primary' href='{BASE}/i/{id}/{step}'>Continuar</a><button class='sm ghost danger'>Cancelar</button></form></div>",
            esc(&file),
            kind.label()
        )
    }
    s + "</article>"
}
/// Lo que el perfil puede exportar.
fn exports() -> String {
    let may = team::can(perms::M::Datos, perms::A::Exportar);
    let tiles: String = export::KINDS
        .iter()
        .filter(|e| may && export::may(e))
        .map(|e| {
            let to = format!("{BASE}/exportar?tipo={}", e.what);
            // Con el verbo: los mismos nombres salen arriba, en lo que se importa.
            let label = format!("Exportar {}{}", e.label[..1].to_lowercase(), &e.label[1..]);
            tile(&to, e.icon, &label, e.hint)
        })
        .collect();
    let none = if tiles.is_empty() {
        "<p class=muted>Tu perfil no puede exportar datos de ningún módulo.</p>"
    } else {
        ""
    };
    format!("<h2>Exportar</h2><div class=tiles>{tiles}</div>{none}")
}
fn templates() -> String {
    let mut s = String::from(
        "<h2>Plantillas</h2><article><p>Libros de Excel listos para rellenar, con los encabezados, los formatos, las listas de valores y unas filas de ejemplo que no se importan.</p>",
    );
    for k in Kind::ALL.into_iter().filter(|k| import::kind_may(*k)) {
        s += &format!(
            "<div class=row><div><b>{}</b><small>{}</small></div><span class=links><a class=link href='{BASE}/plantilla/{}.xlsx'>{}Excel</a><a class=link href='{BASE}/plantilla/{}.csv'>{}CSV</a></span></div>",
            k.label(),
            k.hint(),
            k.slug(),
            ui::icon("download"),
            k.slug(),
            ui::icon("download"),
        )
    }
    s + "</article>"
}
fn recent(db: &Database) -> String {
    let list = batches(db);
    let body = if list.is_empty() {
        format!(
            "<article>{}</article>",
            ui::empty(
                "history",
                "Todavía no has importado nada",
                if undoes_any() {
                    "Cuando completes una importación aparecerá aquí, con su informe y la opción de deshacerla."
                } else {
                    "Cuando completes una importación aparecerá aquí, con su informe."
                },
                ""
            )
        )
    } else {
        format!(
            "{}<a class=link href='{BASE}/historial'>Ver todo el historial →</a>",
            table(&list[..list.len().min(5)])
        )
    };
    format!("<h2>Últimas importaciones</h2>{body}")
}
/// ¿Puede deshacer importaciones de algún tipo?
fn undoes_any() -> bool {
    Kind::ALL.into_iter().any(undoes)
}
/// Configuraciones de columnas guardadas, con el botón para borrarlas.
fn presets(db: &Database) -> String {
    let presets = import::presets(db);
    if presets.is_empty() {
        return String::new();
    }
    let mut s = String::from("<h2>Configuraciones de columnas guardadas</h2><article>");
    for p in presets {
        s += &format!(
            "<div class=row><div><b>{}</b><small>{} · {} · guardada el {}</small></div></div><details><summary>Eliminar</summary><form method=post action='{BASE}/configuracion'><input type=hidden name=tipo value='{}'><input type=hidden name=nombre value='{}'><label class=wide><input type=checkbox required> Confirmo la eliminación</label><button class=danger>Eliminar</button></form></details>",
            esc(&p.name),
            p.kind().map_or("", Kind::label),
            plural(p.map.len(), "columna", "columnas"),
            ui::moment(&p.saved),
            esc(&p.kind),
            esc(&p.name),
        )
    }
    s + "</article>"
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Forget {
    tipo: String,
    nombre: String,
}
pub async fn forget(State(db): State<Db>, Form(f): Form<Forget>) -> Response {
    if !import::preset_may(Kind::parse(&f.tipo)) {
        return wizard::forbidden();
    }
    if records::forget_preset(&db, &f.tipo, &f.nombre).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Redirect::to(BASE).into_response()
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Find {
    q: String,
}
impl Find {
    /// ¿Es la importación que se busca? Se mira lo que enseña su fila.
    fn picks(&self) -> impl Fn(&Batch) -> bool {
        let q = search::Query::new(&self.q);
        move |b| {
            q.finds(&[
                &format!("N.º {}", b.id),
                &b.file,
                kind_of(b).label(),
                &ui::moment(&b.at),
                &b.by,
                b.state.text(),
            ])
        }
    }
}
pub async fn history(State(db): State<Db>, Query(f): Query<Find>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Ver) {
        return wizard::forbidden();
    }
    let mut list = batches(&db);
    let none = list.is_empty();
    list.retain(f.picks());
    let find = if none {
        String::new()
    } else {
        let hint = "Archivo, tipo o persona";
        let to = format!("{BASE}/historial");
        ui::finder(&to, ("", ""), "Buscar importación", hint, &f.q)
    };
    let body = if none {
        format!(
            "<article>{}</article>",
            ui::empty(
                "history",
                "Todavía no has importado nada",
                "Cuando completes una importación aparecerá aquí.",
                &format!("<a class='btn primary' href='{BASE}/importar'>Importar datos</a>")
            )
        )
    } else if list.is_empty() {
        format!(
            "<article>{}</article>",
            ui::empty(
                "search",
                "Sin coincidencias",
                "Ninguna importación coincide con la búsqueda.",
                &format!("<a class=btn href='{BASE}/historial'>Ver todas</a>")
            )
        )
    } else {
        table(&list)
    };
    Html(page(&format!(
        "{}{}{find}{body}",
        ui::back(BASE, "Importar y exportar"),
        ui::header("Importar", "Historial de importaciones", if undoes_any() { "Cada importación con su informe. Puedes deshacer una importación completa sin tocar el resto de tus datos." } else { "Cada importación con su informe." }, &format!("<a class='btn primary' href='{BASE}/importar'>{}Importar datos</a>", ui::icon("upload"))),
    )))
    .into_response()
}
fn missing() -> Response {
    wizard::sorry(
        StatusCode::NOT_FOUND,
        "Importación no encontrada",
        "Esta importación no existe en el historial.",
        &format!("{BASE}/historial"),
        "Ver el historial",
    )
}
