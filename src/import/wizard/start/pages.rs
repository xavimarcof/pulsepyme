//! Páginas para elegir el tipo de datos y el archivo, recepción de la subida y cancelación.
use super::*;
use crate::import::wizard::pages::size;
use web::page;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Start {
    tipo: String,
}
/// Los tipos de datos que la persona puede importar.
pub fn kinds() -> String {
    let tiles: String = Kind::ALL
        .into_iter()
        .filter(|k| kind_may(*k))
        .map(|k| {
            format!(
                "<a href='{BASE}/importar?tipo={}'>{}<b>{}</b><small>{}</small></a>",
                k.slug(),
                ui::icon(k.icon()),
                k.label(),
                k.hint()
            )
        })
        .collect();
    if tiles.is_empty() {
        return "<p class=muted>Tu perfil no puede importar datos de ningún módulo.</p>".into();
    }
    format!("<div class='tiles kinds'>{tiles}</div>")
}
pub async fn start(Query(q): Query<Start>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    let Some(kind) = Kind::parse(&q.tipo).filter(|k| kind_may(*k)) else {
        let mut s = format!(
            "{}{}{}{}",
            ui::back(BASE, "Importar y exportar"),
            ui::header(
                "Importar",
                "¿Qué quieres importar?",
                "Elige el tipo de datos de tu archivo. Cada tipo tiene su propia plantilla.",
                ""
            ),
            steps(1, &[]),
            kinds(),
        );
        s += &note(
            "info",
            "<p>Tus archivos se procesan únicamente en este servidor: no se envían a ningún servicio externo. Nada se guarda en el CRM hasta que confirmes en el último paso.</p>",
        );
        return Html(page(&s)).into_response();
    };
    let slug = kind.slug();
    let wanted: Vec<String> = fields::fields(kind)
        .iter()
        .filter(|f| f.key != "id_crm" && f.key != "id_externo")
        .map(|f| {
            if f.required {
                format!("<b>{}</b>", f.label)
            } else {
                f.label.to_owned()
            }
        })
        .collect();
    let extra = if kind == Kind::Invoices {
        note(
            "info",
            "<p>Las facturas importadas se guardan como <b>documentos externos de consulta</b>. No generan facturas fiscales nuevas, no alteran tu numeración y no se envían a Hacienda ni a VERI*FACTU.</p>",
        )
    } else {
        String::new()
    };
    let body = format!(
        "{}{}{}{extra}<div class=grid><article><h2>Sube tu archivo</h2><form class=upl method=post enctype='multipart/form-data' action='{BASE}/importar?tipo={slug}'><label class='drop wide'>{}<b>Arrastra aquí tu archivo</b><span>o pulsa para elegirlo en tu dispositivo</span><input type=file name=archivo required accept='.xlsx,.xls,.csv,.tsv,.txt,text/csv,text/tab-separated-values,application/vnd.ms-excel,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'></label><small class=wide>Excel (XLSX o XLS), CSV con coma o punto y coma, o TSV · hasta {} · hasta {} filas y {} columnas.</small><div class=acts><button class=primary>{}Subir y comprobar</button><a class=btn href='{BASE}/importar'>Cambiar el tipo de datos</a></div></form></article><article><h2>¿Empiezas de cero?</h2><p>Descarga la plantilla, rellénala y súbela. Lleva los encabezados, los formatos y unas filas de ejemplo que no se importan.</p><div class=acts><a class=btn href='{BASE}/plantilla/{slug}.xlsx'>{}Plantilla Excel</a><a class=btn href='{BASE}/plantilla/{slug}.csv'>{}Plantilla CSV</a></div><h3>Datos que puedes traer</h3><p class=fine>{}</p><p class=fine>Los nombres de tus columnas no tienen que coincidir: en el paso «Columnas» eliges a qué campo va cada una.</p></article></div>",
        ui::back(BASE, "Importar y exportar"),
        ui::header(
            &format!("Importar · {}", kind.label()),
            "Sube el archivo",
            kind.hint(),
            ""
        ),
        steps(2, &[(1, format!("{BASE}/importar"))]),
        ui::icon("file-up"),
        size(MAX_FILE),
        thousands(MAX_ROWS),
        MAX_COLS,
        ui::icon("upload"),
        ui::icon("file-spreadsheet"),
        ui::icon("file-text"),
        wanted.join(" · "),
    );
    Html(page(&body)).into_response()
}
impl From<axum::extract::multipart::MultipartError> for Refusal {
    fn from(e: axum::extract::multipart::MultipartError) -> Self {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Refusal::TooBig
        } else {
            Refusal::Cut
        }
    }
}
impl Refusal {
    fn page(self, kind: Kind) -> Response {
        let again = format!("{BASE}/importar?tipo={}", kind.slug());
        let bad = |status: StatusCode, title: &str, text: &str| {
            sorry(status, title, text, &again, "Elegir otro archivo")
        };
        const BAD: StatusCode = StatusCode::BAD_REQUEST;
        match self {
            Refusal::TooBig => bad(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Archivo demasiado grande",
                &format!(
                    "El archivo supera el tamaño máximo de {}. Divídelo en varios archivos o elimina las hojas y columnas que no necesites.",
                    size(MAX_FILE)
                ),
            ),
            Refusal::Cut => bad(
                BAD,
                "No se ha recibido el archivo",
                "La subida se ha interrumpido. Comprueba la conexión y vuelve a intentarlo.",
            ),
            Refusal::Unsaved => bad(
                BAD,
                "No se ha podido preparar la importación",
                Trouble::Internal.explain(),
            ),
            Refusal::Missing => bad(
                BAD,
                "Falta el archivo",
                "Elige un archivo de Excel o CSV antes de continuar.",
            ),
            Refusal::Empty => bad(BAD, "Archivo vacío", Trouble::Empty.explain()),
            Refusal::Unreadable(why) => bad(BAD, "No se puede leer el archivo", why.explain()),
            Refusal::Busy => sorry(
                StatusCode::CONFLICT,
                "Ya tienes importaciones abiertas",
                "Termina o cancela una de las importaciones que tienes a medias antes de empezar otra.",
                BASE,
                "Ver importaciones abiertas",
            ),
        }
    }
}
/// Recibe el formulario. El cuerpo se lee hasta el final antes de responder (descartando lo que
/// sobra del límite): así el navegador recibe el mensaje de error en lugar de un corte de
/// conexión a media subida.
async fn receive(form: &mut axum::extract::Multipart, dir: &FsPath) -> Result<Upload, Refusal> {
    let mut found = None;
    let mut refused = None;
    while let Some(mut field) = form.next_field().await? {
        if field.name() != Some("archivo") || found.is_some() {
            while field.chunk().await?.is_some() {}
            continue;
        }
        let file = clean_name(field.file_name().unwrap_or_default());
        let mut incoming = Incoming::new(dir);
        while let Some(chunk) = field.chunk().await? {
            incoming.write(&chunk)
        }
        incoming.sync();
        refused = incoming.refused;
        found = Some(Upload {
            file,
            size: incoming.size,
            digest: incoming
                .hash
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        })
    }
    if let Some(why) = refused {
        return Err(why);
    }
    match found {
        None => Err(Refusal::Missing),
        Some(up) if up.size == 0 => Err(Refusal::Empty),
        Some(up) => Ok(up),
    }
}
pub async fn upload(
    State(db): State<Db>,
    Query(q): Query<Start>,
    mut form: axum::extract::Multipart,
) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    let Some(kind) = Kind::parse(&q.tipo).filter(|k| kind_may(*k)) else {
        return Redirect::to(&format!("{BASE}/importar")).into_response();
    };
    let (id, dir) = match reserve() {
        Ok(new) => new,
        Err(why) => return why.page(kind),
    };
    let received = receive(&mut form, &dir).await;
    match open(&db, kind, received, &id, &dir).await {
        Ok(()) => Redirect::to(&format!("{BASE}/i/{id}/archivo")).into_response(),
        Err(why) => why.page(kind),
    }
}
pub async fn cancel(Path(id): Path<String>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    if with(&id, |_| ()).is_some() {
        discard(&id)
    }
    Redirect::to(BASE).into_response()
}
