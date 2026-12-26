//! Importación y exportación de hojas de cálculo. Aquí, las rutas, quién puede importar cada tipo de
//! datos y el cuidado de la memoria y del disco.
pub mod analysis;
pub mod apply;
mod card;
pub mod export;
pub mod fields;
pub mod history;
mod pages;
pub mod records;
pub mod sheets;
pub mod templates;
pub mod values;
pub mod wizard;
pub mod worker;

use crate::*;
pub use card::{ficha, profile};
pub use pages::{links, trim_slow};

/// Rutas de «Importar y exportar», relativas a `/crm`.
pub fn routes() -> Router<Db> {
    // Margen sobre el máximo del archivo: lo que lo supera se descarta mientras se recibe para
    // poder contestar con un mensaje claro; por encima de este tope la conexión se corta.
    let upload = axum::extract::DefaultBodyLimit::max(3 * wizard::MAX_FILE);
    Router::new()
        .route("/datos", get(history::hub))
        .route(
            "/datos/importar",
            get(wizard::start).post(wizard::upload).layer(upload),
        )
        .route(
            "/datos/i/{id}/archivo",
            get(wizard::file_page).post(wizard::file_save),
        )
        .route(
            "/datos/i/{id}/columnas",
            get(wizard::columns_page).post(wizard::columns_save),
        )
        .route("/datos/i/{id}/progreso", get(wizard::progress))
        .route(
            "/datos/i/{id}/revisar",
            get(wizard::review_page).post(wizard::review_save),
        )
        .route("/datos/i/{id}/fila/{n}", get(wizard::row_page))
        .route(
            "/datos/i/{id}/confirmar",
            get(wizard::confirm_page).post(wizard::confirm),
        )
        .route("/datos/i/{id}/cancelar", post(wizard::cancel))
        .route("/datos/historial", get(history::history))
        .route("/datos/configuracion", post(history::forget))
        .route("/datos/lote/{id}", get(history::batch))
        .route(
            "/datos/lote/{id}/deshacer",
            get(history::undo_page).post(history::undo),
        )
        .route("/datos/lote/{id}/{file}", get(history::report_file))
        .route("/datos/plantilla/{file}", get(templates::download))
        .route("/datos/exportar", get(export::form))
        .route("/datos/exportar/archivo", get(export::file))
        .route("/historico", get(history::past_page))
        .layer(axum::middleware::from_fn(pages::trim))
}

/// ¿Puede la persona importar este tipo de datos? Hace falta el permiso general
/// de importación y el de «Importar» del módulo al que van a parar.
pub fn kind_may(kind: fields::Kind) -> bool {
    use perms::{A, M};
    team::can(M::Datos, A::Importar)
        && match kind {
            fields::Kind::Clients => {
                team::can(M::Contactos, A::Importar) || team::can(M::Leads, A::Importar)
            }
            fields::Kind::Products => team::can(M::Catalogo, A::Importar),
            fields::Kind::Deals => team::can(M::Oportunidades, A::Importar),
            fields::Kind::Projects => team::can(M::Proyectos, A::Importar),
            // Las facturas históricas son de toda la empresa.
            fields::Kind::Invoices => team::scope(M::Facturacion, A::Importar) == perms::ALL,
        }
}
/// De quién es lo que se importa sin decir responsable. Como en un alta a mano: de nadie si la persona puede
/// crear registros para toda la empresa, y suyo si no llega a tanto o si dejaría de verlo al guardarlo.
fn responsible(kind: fields::Kind) -> String {
    use perms::{A, M};
    let modules: &[M] = match kind {
        fields::Kind::Projects => &[M::Proyectos],
        fields::Kind::Clients | fields::Kind::Deals | fields::Kind::Invoices => {
            &[M::Leads, M::Contactos]
        }
        fields::Kind::Products => &[],
    };
    // Un módulo al que no llega no cuenta: ahí tampoco vería lo suyo.
    let partial = |m: &M| {
        [A::Ver, A::Crear, A::Importar]
            .iter()
            .any(|a| (1..perms::ALL).contains(&team::scope(*m, *a)))
    };
    if modules.iter().any(partial) {
        team::login()
    } else {
        String::new()
    }
}
/// ¿Puede la persona usar esta ficha del CRM al importar? Con clientes, compararla y cambiarla; con lo
/// demás, colgar de ella lo que se importa. Se mira al comprobar el archivo y otra vez al guardar.
pub fn card_may(kind: fields::Kind, c: &Contact) -> bool {
    use perms::{A, M};
    match kind {
        fields::Kind::Clients => team::card(A::Importar, c),
        fields::Kind::Deals => team::on(M::Oportunidades, A::Importar, c),
        // Un proyecto o una factura solo citan al cliente: basta con verlo, como en un alta a mano.
        fields::Kind::Projects | fields::Kind::Invoices => team::sees(c),
        fields::Kind::Products => false,
    }
}
/// ¿Puede la persona crear al importar una ficha en esta fase? Un lead, con el «Importar» de Leads o si ya
/// los da de alta a mano. Lo demás es de Contactos.
pub fn stage_may(stage: Stage) -> bool {
    use perms::{A, M};
    if stage == Stage::Lead {
        team::can(M::Leads, A::Importar) || team::can(M::Leads, A::Crear)
    } else {
        team::can(M::Contactos, A::Importar)
    }
}
/// ¿Puede la persona cambiar este campo de una ficha a este valor? El responsable, también el de sus
/// oportunidades, la fase y el correo piden lo mismo que en la ficha. Los demás, solo «Importar».
pub fn field_may(c: &Contact, key: &str, value: &str) -> bool {
    match key {
        "assigned" | "owner" => team::card(perms::A::Asignar, c),
        // El de quien solo ve parte de las fichas se guarda como pendiente, en otro campo.
        "email" => value.is_empty() || !private_email_review(),
        "stage" => {
            let (module, action) = cards::stage_need(c.stage, Stage::parse(value));
            team::reach(module, action, &c.assigned, &c.shared)
        }
        _ => true,
    }
}
/// ¿Puede quedar a cargo de `who` lo que se crea al importar? De nadie o de quien le toca (`responsible`),
/// siempre. De otra persona, si quien importa puede asignar ese registro (`may`).
pub fn owner_may(kind: fields::Kind, who: &str, may: bool) -> bool {
    who.is_empty() || may || who == responsible(kind)
}
/// Lo mismo con una ficha nueva, la cree la importación que la cree: hay que poder asignarla cuando aún es de
/// quien le toca.
pub fn card_owner_may(c: &Contact) -> bool {
    let kind = fields::Kind::Clients;
    let new = Contact {
        stage: c.stage,
        assigned: responsible(kind),
        ..Default::default()
    };
    owner_may(kind, &c.assigned, field_may(&new, "assigned", &c.assigned))
}
/// ¿Puede la persona elegir el responsable de algún registro de este tipo? Si no, el del archivo ni se mira:
/// decir si existe, o cuáles hay, le daría las cuentas del equipo.
pub fn assigns(kind: fields::Kind) -> bool {
    use perms::{A, M};
    match kind {
        fields::Kind::Clients | fields::Kind::Deals => {
            team::can(M::Leads, A::Asignar) || team::can(M::Contactos, A::Asignar)
        }
        fields::Kind::Projects => team::can(M::Proyectos, A::Asignar),
        fields::Kind::Products | fields::Kind::Invoices => false,
    }
}
/// Lo que, además de colgarle una oportunidad, puede hacer la persona con una ficha.
#[derive(Clone, Copy)]
pub struct Say {
    /// Elegir el responsable de la oportunidad.
    pub owner: bool,
    /// Pasar la ficha a Cliente.
    pub client: bool,
}
impl Say {
    pub fn on(c: &Contact) -> Self {
        Say {
            owner: field_may(c, "owner", ""),
            client: field_may(c, "stage", Stage::Client.text()),
        }
    }
}
/// ¿Puede la persona usar las configuraciones de columnas de este tipo de datos? Son de toda la empresa. Las
/// de un tipo que no se reconoce son de quien puede importarlo todo.
pub fn preset_may(kind: Option<fields::Kind>) -> bool {
    kind.map_or_else(|| fields::Kind::ALL.into_iter().all(kind_may), kind_may)
}
/// Configuraciones de columnas que la persona puede usar.
pub fn presets(db: &Database) -> Vec<records::Preset> {
    let mut list = records::presets(db).unwrap_or_default();
    list.retain(|p| preset_may(p.kind()));
    list
}

/// Escritor de archivos temporales que vuelca a disco por tramos.
///
/// El servicio tiene un tope de memoria ajustado y el núcleo frena en seco (hasta un par de
/// segundos) a quien acumula demasiadas páginas pendientes de escribir. Volcando cada pocos
/// megas, los temporales nunca llegan a ese umbral ni dejan trabajo atrasado que después
/// pague el guardado de la importación.
pub struct Steady {
    out: std::io::BufWriter<std::fs::File>,
    pending: usize,
}
/// Bytes que se dejan acumular antes de volcar a disco.
pub const STEADY_STEP: usize = 4 << 20;
impl Steady {
    pub fn new(file: std::fs::File) -> Self {
        Self {
            out: std::io::BufWriter::new(file),
            pending: 0,
        }
    }
    /// Termina de escribir y deja el archivo completamente volcado.
    pub fn finish(&mut self) -> std::io::Result<()> {
        std::io::Write::flush(&mut self.out)?;
        self.pending = 0;
        self.out.get_ref().sync_data()
    }
}
impl std::io::Write for Steady {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.out.write(buf)?;
        self.pending += n;
        if self.pending >= STEADY_STEP {
            self.finish()?
        }
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

/// Volcado continuo de la base de datos mientras se guarda un lote grande.
///
/// Guardar o deshacer una importación escribe decenas de megas de golpe y eso se hace en el
/// hilo que atiende a todos los usuarios. Si esas páginas se acumulan sin volcar, el núcleo
/// detiene la escritura un par de segundos (ver `Steady`) y con ella el CRM entero. Este
/// ayudante pide al sistema, desde otro hilo, que las vaya volcando mientras dura el guardado.
/// Solo adelanta lo que el sistema haría por su cuenta: no cambia qué se escribe ni cuándo
/// queda confirmada la transacción.
pub struct Flushing {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Flushing {
    pub fn start() -> Self {
        use std::sync::atomic::Ordering;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::fs::File::open("crm.redb").ok().map(|file| {
            std::thread::spawn(move || {
                while !flag.load(Ordering::Relaxed) {
                    let _ = file.sync_data();
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            })
        });
        Self { stop, thread }
    }
}
impl Drop for Flushing {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Devuelve al sistema la memoria que ha quedado libre tras una operación pesada (leer un
/// archivo, comprobarlo, importarlo o exportar). El servicio tiene un tope de memoria ajustado
/// y el asignador, por sí solo, la retiene.
pub fn relax() {
    #[cfg(target_env = "gnu")]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: función de glibc sin requisitos previos; solo libera páginas ya sin uso.
        unsafe {
            malloc_trim(0);
        }
    }
}
/// Limita las arenas del asignador: los hilos auxiliares de la importación no deben multiplicar
/// la memoria retenida. Se llama una vez al arrancar.
pub fn tune() {
    #[cfg(target_env = "gnu")]
    {
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        const M_ARENA_MAX: i32 = -8;
        // SAFETY: ajuste de glibc documentado; se invoca antes de crear hilos auxiliares.
        unsafe {
            mallopt(M_ARENA_MAX, 2);
        }
    }
}
