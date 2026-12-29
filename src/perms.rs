//! Catálogo de permisos: módulos, acciones, alcances, plantillas de rol y la
//! política de rutas. Es la única fuente de verdad de lo que existe y de quién
//! puede pedirlo. No lee ni escribe datos.
use std::collections::{BTreeMap, BTreeSet};

/// Niveles de alcance de un permiso, de menor a mayor. Cada nivel incluye los anteriores.
pub const NONE: u8 = 0;
pub const OWN: u8 = 1;
pub const SHARED: u8 = 2;
pub const TEAM: u8 = 3;
pub const DEPT: u8 = 4;
pub const ALL: u8 = 5;
pub const SCOPES: [(u8, &str, &str); 6] = [
    (NONE, "Sin acceso", "No puede usarlo."),
    (
        OWN,
        "Solo los suyos",
        "Registros propios o que tiene asignados.",
    ),
    (
        SHARED,
        "Suyos y compartidos",
        "Además, los que otra persona ha compartido con él de forma expresa.",
    ),
    (
        TEAM,
        "Su equipo",
        "Además, los de las personas de sus equipos y de quienes dependen de él.",
    ),
    (
        DEPT,
        "Su departamento",
        "Además, los de todas las personas de su departamento.",
    ),
    (ALL, "Toda la empresa", "Todos los registros de la empresa."),
];
pub fn scope_label(s: u8) -> &'static str {
    SCOPES
        .iter()
        .find(|(v, _, _)| *v == s)
        .map_or("Sin acceso", |(_, l, _)| l)
}

macro_rules! catalog {
    ($name:ident, $all:ident, $count:ident, { $($v:ident = $key:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum $name { $($v),+ }
        pub const $all: &[$name] = &[$($name::$v),+];
        #[allow(dead_code)]
        pub const $count: usize = $all.len();
        impl $name {
            pub fn key(self) -> &'static str { match self { $($name::$v => $key),+ } }
            #[allow(dead_code)]
            pub fn parse(key: &str) -> Option<Self> { match key { $($key => Some($name::$v),)+ _ => None } }
        }
    };
}
catalog!(A, ACTIONS, NA, {
    Ver = "ver",
    Crear = "crear",
    Editar = "editar",
    Eliminar = "eliminar",
    Archivar = "archivar",
    Restaurar = "restaurar",
    Asignar = "asignar",
    Aprobar = "aprobar",
    Enviar = "enviar",
    Descargar = "descargar",
    Importar = "importar",
    Exportar = "exportar",
    Ejecutar = "ejecutar",
    Configurar = "configurar",
    Informes = "informes",
    Importes = "importes",
});
impl A {
    pub fn label(self) -> &'static str {
        match self {
            A::Ver => "Ver",
            A::Crear => "Crear",
            A::Editar => "Editar",
            A::Eliminar => "Eliminar",
            A::Archivar => "Archivar",
            A::Restaurar => "Restaurar",
            A::Asignar => "Asignar",
            A::Aprobar => "Aprobar",
            A::Enviar => "Enviar",
            A::Descargar => "Descargar",
            A::Importar => "Importar",
            A::Exportar => "Exportar",
            A::Ejecutar => "Ejecutar",
            A::Configurar => "Configurar",
            A::Informes => "Consultar informes",
            A::Importes => "Consultar importes económicos",
        }
    }
    /// Etiqueta corta para la cabecera de la matriz.
    pub fn short(self) -> &'static str {
        match self {
            A::Informes => "Informes",
            A::Importes => "Importes",
            other => other.label(),
        }
    }
    fn letter(self) -> char {
        match self {
            A::Ver => 'V',
            A::Crear => 'C',
            A::Editar => 'E',
            A::Eliminar => 'X',
            A::Archivar => 'A',
            A::Restaurar => 'R',
            A::Asignar => 'S',
            A::Aprobar => 'P',
            A::Enviar => 'N',
            A::Descargar => 'D',
            A::Importar => 'I',
            A::Exportar => 'O',
            A::Ejecutar => 'J',
            A::Configurar => 'G',
            A::Informes => 'F',
            A::Importes => 'M',
        }
    }
}
catalog!(M, MODULES, NM, {
    Mando = "mando",
    Agenda = "agenda",
    Revision = "revision",
    Leads = "leads",
    Contactos = "contactos",
    Oportunidades = "oportunidades",
    Seguimientos = "seguimientos",
    Presupuestos = "presupuestos",
    Contratos = "contratos",
    Catalogo = "catalogo",
    Tarifas = "tarifas",
    Proyectos = "proyectos",
    Tablero = "tablero",
    Calendario = "calendario",
    Gantt = "gantt",
    Tareas = "tareas",
    Documentos = "documentos",
    Facturacion = "facturacion",
    Rectificativas = "rectificativas",
    Cobros = "cobros",
    Vencimientos = "vencimientos",
    Informes = "informes",
    Asistente = "asistente",
    Agentes = "agentes",
    Buzon = "buzon",
    Correo = "correo",
    BuzonLectura = "buzon_lectura",
    BuzonPersonal = "buzon_personal",
    CorreoRespuestas = "correo_respuestas",
    CorreoReenvios = "correo_reenvios",
    CorreoProgramado = "correo_programado",
    CorreoCuentas = "correo_cuentas",
    CorreoReglas = "correo_reglas",
    Whatsapp = "whatsapp",
    Datos = "datos",
    Usuarios = "usuarios",
    Roles = "roles",
    Equipos = "equipos",
    Seguridad = "seguridad",
    Auditoria = "auditoria",
    Empresa = "empresa",
    Integraciones = "integraciones",
    Mcp = "mcp",
    Automatizaciones = "automatizaciones",
    Copias = "copias",
});

// Campos sensibles que un rol puede ocultar aunque vea el registro.
catalog!(Field, FIELDS, NF, {
    Fiscal = "fiscal",
    Notas = "notas",
});
impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Field::Fiscal => "Información fiscal",
            Field::Notas => "Notas internas y actividad",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Field::Fiscal => {
                "NIF y domicilio fiscal de los clientes, en fichas, listados y exportaciones."
            }
            Field::Notas => {
                "Notas internas de la ficha y de las oportunidades, y el historial de actividad."
            }
        }
    }
    pub fn bit(self) -> u8 {
        1 << self as u8
    }
}

pub struct Info {
    /// Solo lo usan las pruebas: comprueban que la tabla sigue el orden del catálogo.
    #[cfg_attr(not(test), allow(dead_code))]
    pub m: M,
    pub label: &'static str,
    pub group: &'static str,
    pub hint: &'static str,
    /// El permiso admite alcance por propietario del registro.
    pub scoped: bool,
    /// Acciones que existen de verdad en este módulo, con lo que permite cada una.
    pub acts: &'static [(A, &'static str)],
    /// Módulos que hay que poder ver para que este tenga efecto.
    pub needs: &'static [M],
}
pub const GROUPS: [&str; 7] = [
    "Principal",
    "Comercial",
    "Operaciones",
    "Finanzas",
    "Inteligencia artificial",
    "Comunicación",
    "Administración",
];
pub const INFO: [Info; NM] = [
    Info {
        m: M::Mando,
        label: "Centro de mando",
        group: "Principal",
        hint: "Panel de dirección con indicadores de facturación, cobros y actividad de toda la empresa.",
        scoped: false,
        acts: &[
            (A::Ver, "Abrir el centro de mando como página de inicio."),
            (
                A::Configurar,
                "Fijar el objetivo mensual de facturación, si también ve los importes.",
            ),
            (
                A::Importes,
                "Ver las cifras en euros de los indicadores del panel.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Agenda,
        label: "Agenda",
        group: "Principal",
        hint: "Lista de seguimientos pendientes ordenados por fecha.",
        scoped: false,
        acts: &[(A::Ver, "Abrir la agenda y ver su contador en el menú.")],
        needs: &[M::Seguimientos],
    },
    Info {
        m: M::Revision,
        label: "Por revisar",
        group: "Principal",
        hint: "Propuestas que prepara la IA a partir del correo recibido.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver las propuestas pendientes de sus fichas."),
            (
                A::Aprobar,
                "Aceptar o descartar propuestas: datos, tareas y respuestas.",
            ),
        ],
        needs: &[M::Contactos],
    },
    Info {
        m: M::Leads,
        label: "Leads",
        group: "Comercial",
        hint: "Fichas en fase «Lead»: contactos nuevos todavía sin oportunidad.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver las fichas en fase Lead."),
            (A::Crear, "Registrar leads nuevos."),
            (
                A::Editar,
                "Cambiar datos, anotar y mover un lead a otra fase.",
            ),
            (A::Archivar, "Archivar un lead."),
            (
                A::Asignar,
                "Cambiar el responsable de un lead o compartirlo.",
            ),
            (A::Importar, "Crear leads desde Excel o CSV."),
            (A::Exportar, "Descargar leads a Excel o CSV."),
        ],
        needs: &[],
    },
    Info {
        m: M::Contactos,
        label: "Contactos",
        group: "Comercial",
        hint: "Fichas de oportunidades, clientes y archivados. Incluye el nombre de su empresa.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver fichas y buscarlas."),
            (
                A::Editar,
                "Cambiar datos de contacto y de la ficha, anotar y cambiar de fase.",
            ),
            (A::Archivar, "Archivar una ficha."),
            (A::Restaurar, "Recuperar una ficha archivada."),
            (
                A::Asignar,
                "Cambiar el responsable de una ficha o compartirla.",
            ),
            (A::Importar, "Crear o actualizar fichas desde Excel o CSV."),
            (A::Exportar, "Descargar fichas a Excel o CSV."),
        ],
        needs: &[],
    },
    Info {
        m: M::Oportunidades,
        label: "Oportunidades",
        group: "Comercial",
        hint: "Embudo comercial y oportunidades de cada ficha.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver el tablero comercial y las oportunidades."),
            (A::Crear, "Abrir oportunidades en una ficha."),
            (A::Editar, "Marcar oportunidades como ganadas o perdidas."),
            (A::Importar, "Crear oportunidades desde Excel o CSV."),
            (A::Exportar, "Descargar oportunidades a Excel o CSV."),
            (A::Importes, "Ver el importe estimado de cada oportunidad."),
        ],
        needs: &[M::Contactos],
    },
    Info {
        m: M::Seguimientos,
        label: "Seguimientos",
        group: "Comercial",
        hint: "Llamadas, reuniones y tareas comerciales programadas en las fichas.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver los seguimientos de las fichas."),
            (A::Crear, "Programar seguimientos."),
            (A::Editar, "Completar y reprogramar seguimientos."),
            (
                A::Eliminar,
                "Cancelar seguimientos. Quedan en el historial, no se borran.",
            ),
            (A::Importar, "Crear seguimientos desde Excel o CSV."),
            (A::Exportar, "Descargar seguimientos a Excel o CSV."),
        ],
        needs: &[M::Contactos],
    },
    Info {
        m: M::Presupuestos,
        label: "Presupuestos",
        group: "Comercial",
        hint: "Presupuestos de cada ficha y su listado.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver presupuestos y su estado."),
            (A::Crear, "Crear borradores de presupuesto."),
            (
                A::Editar,
                "Añadir o quitar conceptos y condiciones de un borrador.",
            ),
            (
                A::Aprobar,
                "Marcar un presupuesto como enviado, aceptado o rechazado.",
            ),
            (A::Descargar, "Descargar el PDF del presupuesto."),
            (A::Exportar, "Descargar presupuestos a Excel o CSV."),
            (A::Importes, "Ver precios, impuestos y totales."),
        ],
        needs: &[M::Contactos],
    },
    Info {
        m: M::Contratos,
        label: "Contratos",
        group: "Comercial",
        hint: "Contratos preparados sobre presupuestos aceptados y su firma.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver contratos y su estado de firma."),
            (A::Crear, "Preparar el contrato de un presupuesto aceptado."),
            (A::Editar, "Corregir las cláusulas antes de la firma."),
            (A::Aprobar, "Registrar una firma presencial."),
            (
                A::Enviar,
                "Invitar al cliente a firmar en remoto, si ve los importes del presupuesto.",
            ),
            (
                A::Descargar,
                "Descargar el PDF del contrato, si ve los importes del presupuesto.",
            ),
        ],
        needs: &[M::Presupuestos],
    },
    Info {
        m: M::Catalogo,
        label: "Catálogo",
        group: "Comercial",
        hint: "Gestión de productos y servicios con su precio.",
        scoped: false,
        acts: &[
            (
                A::Ver,
                "Abrir el catálogo completo, incluidos los archivados.",
            ),
            (A::Crear, "Añadir productos o servicios."),
            (A::Editar, "Cambiar nombre, precio e impuestos."),
            (A::Archivar, "Archivar un producto."),
            (A::Restaurar, "Reactivar un producto archivado."),
            (A::Importar, "Cargar productos desde Excel o CSV."),
            (A::Exportar, "Descargar el catálogo completo."),
        ],
        needs: &[],
    },
    Info {
        m: M::Tarifas,
        label: "Tarifas",
        group: "Comercial",
        hint: "Consulta de los precios vigentes para preparar presupuestos.",
        scoped: false,
        acts: &[
            (A::Ver, "Consultar la lista de precios en vigor."),
            (A::Exportar, "Descargar las tarifas en vigor."),
        ],
        needs: &[],
    },
    Info {
        m: M::Proyectos,
        label: "Proyectos",
        group: "Operaciones",
        hint: "Proyectos de clientes e internos, con su planificación.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver proyectos, comentarios, enlaces y tiempo."),
            (A::Crear, "Crear proyectos."),
            (
                A::Editar,
                "Cambiar datos, mover de columna, comentar y anotar tiempo.",
            ),
            (A::Archivar, "Archivar proyectos."),
            (A::Restaurar, "Reactivar proyectos archivados."),
            (A::Asignar, "Elegir el responsable de un proyecto."),
            (A::Importar, "Crear proyectos desde Excel o CSV."),
            (A::Exportar, "Descargar proyectos a Excel o CSV."),
            (
                A::Importes,
                "Ver y fijar el coste por hora, el presupuesto interno y la rentabilidad.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Tablero,
        label: "Tablero Kanban",
        group: "Operaciones",
        hint: "Vista de los proyectos por columnas.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver los proyectos en el tablero."),
            (A::Configurar, "Cambiar las columnas del tablero."),
        ],
        needs: &[M::Proyectos],
    },
    Info {
        m: M::Calendario,
        label: "Calendario",
        group: "Operaciones",
        hint: "Vista mensual de entregas de proyectos.",
        scoped: false,
        acts: &[(A::Ver, "Ver los proyectos en el calendario.")],
        needs: &[M::Proyectos],
    },
    Info {
        m: M::Gantt,
        label: "Gantt",
        group: "Operaciones",
        hint: "Cronograma de los proyectos.",
        scoped: false,
        acts: &[(A::Ver, "Ver el cronograma de proyectos.")],
        needs: &[M::Proyectos],
    },
    Info {
        m: M::Tareas,
        label: "Tareas",
        group: "Operaciones",
        hint: "Lista de tareas de cada proyecto.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver las tareas de los proyectos."),
            (A::Crear, "Añadir tareas."),
            (A::Editar, "Marcar tareas como hechas o pendientes."),
        ],
        needs: &[M::Proyectos],
    },
    Info {
        m: M::Documentos,
        label: "Documentos",
        group: "Operaciones",
        hint: "Archivos adjuntos a proyectos, correos importados y PDF de facturas archivados.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver qué archivos hay adjuntos."),
            (
                A::Crear,
                "Adjuntar archivos a un proyecto o importar un correo a una ficha.",
            ),
            (A::Descargar, "Descargar los archivos adjuntos."),
        ],
        needs: &[],
    },
    Info {
        m: M::Facturacion,
        label: "Facturación",
        group: "Finanzas",
        hint: "Fichas fiscales, registro de facturas emitidas e histórico. No emite ni numera facturas.",
        scoped: true,
        acts: &[
            (
                A::Ver,
                "Ver facturas registradas, fichas fiscales e histórico.",
            ),
            (
                A::Crear,
                "Preparar la ficha fiscal de un presupuesto aceptado.",
            ),
            (A::Editar, "Corregir la ficha fiscal y archivar su PDF."),
            (
                A::Aprobar,
                "Registrar una factura ya emitida, con su referencia.",
            ),
            (
                A::Eliminar,
                "Retirar un registro erróneo, solo si no tiene PDF, cobros ni abono.",
            ),
            (
                A::Descargar,
                "Descargar borradores y PDF de facturas archivados.",
            ),
            (A::Importar, "Cargar facturas históricas de otro programa."),
            (A::Exportar, "Descargar el registro de facturas."),
            (A::Importes, "Ver bases, impuestos, totales y saldos."),
        ],
        needs: &[],
    },
    Info {
        m: M::Rectificativas,
        label: "Facturas rectificativas",
        group: "Finanzas",
        hint: "Abonos totales de facturas registradas.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver las rectificativas registradas."),
            (
                A::Crear,
                "Registrar la rectificativa de una factura sin cobros.",
            ),
            (A::Descargar, "Descargar el PDF del abono archivado."),
        ],
        needs: &[M::Facturacion],
    },
    Info {
        m: M::Cobros,
        label: "Cobros",
        group: "Finanzas",
        hint: "Movimientos de cobro y estado de pago de cada factura.",
        scoped: true,
        acts: &[
            (A::Ver, "Ver cobros, saldos y estado de pago."),
            (A::Crear, "Anotar cobros y correcciones."),
            (
                A::Editar,
                "Cambiar el estado de cobro de una factura sin movimientos.",
            ),
            (A::Importes, "Ver los importes cobrados y pendientes."),
        ],
        needs: &[M::Facturacion],
    },
    Info {
        m: M::Vencimientos,
        label: "Vencimientos",
        group: "Finanzas",
        hint: "Fechas de vencimiento de las facturas pendientes.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver vencimientos próximos y facturas vencidas."),
            (A::Editar, "Fijar o cambiar la fecha de vencimiento."),
        ],
        needs: &[M::Cobros],
    },
    Info {
        m: M::Informes,
        label: "Informes",
        group: "Finanzas",
        hint: "Informe comercial.",
        scoped: false,
        acts: &[
            (A::Ver, "Abrir el informe comercial de sus fichas."),
            (
                A::Informes,
                "Leer en él el resumen de facturación y cobros de la empresa.",
            ),
            (A::Importes, "Ver las cifras en euros del informe."),
        ],
        needs: &[],
    },
    Info {
        m: M::Asistente,
        label: "Asistente de IA",
        group: "Inteligencia artificial",
        hint: "Chat integrado. Solo conoce lo que la persona puede ver y nunca cambia nada sin confirmación.",
        scoped: false,
        acts: &[(A::Ver, "Preguntar al asistente y recibir propuestas.")],
        needs: &[],
    },
    Info {
        m: M::Agentes,
        label: "Agentes de IA",
        group: "Inteligencia artificial",
        hint: "Agentes programados. Leen datos de toda la empresa: concede este módulo solo a personas de confianza.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver los agentes y su estado."),
            (A::Crear, "Crear agentes."),
            (A::Editar, "Cambiar instrucciones, modelo y datos que leen."),
            (A::Eliminar, "Eliminar agentes."),
            (
                A::Ejecutar,
                "Lanzar un agente a mano. Puede consumir cuota.",
            ),
            (
                A::Configurar,
                "Activar, pausar y renovar el secreto del webhook.",
            ),
            (
                A::Informes,
                "Leer los informes y sugerencias de los agentes y el resumen diario.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Buzon,
        label: "Bandeja de correo",
        group: "Comunicación",
        hint: "Buzones compartidos de la empresa. El alcance limita los correos a los de sus fichas o conversaciones asignadas.",
        scoped: true,
        acts: &[
            (
                A::Ver,
                "Ver la bandeja de los buzones compartidos a los que tiene acceso: remitente, asunto y extracto.",
            ),
            (
                A::Editar,
                "Marcar como leído, destacar, etiquetar, clasificar y vincular correos con fichas.",
            ),
            (A::Archivar, "Archivar conversaciones."),
            (
                A::Eliminar,
                "Enviar a la papelera o a spam. Nunca elimina definitivamente.",
            ),
            (
                A::Restaurar,
                "Recuperar correos de la papelera, de spam o del archivo.",
            ),
            (A::Asignar, "Asignar conversaciones a una persona."),
            (
                A::Crear,
                "Crear contactos, leads, oportunidades, tareas y seguimientos desde un correo.",
            ),
            (
                A::Exportar,
                "Exportar mensajes y descargar el original de un correo.",
            ),
            (
                A::Configurar,
                "Conectar y desconectar proveedores de correo y su credencial.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Correo,
        label: "Correo electrónico",
        group: "Comunicación",
        hint: "Correos que salen del CRM hacia un contacto.",
        scoped: false,
        acts: &[
            (
                A::Ver,
                "Preparar borradores de correo y descargarlos con el presupuesto.",
            ),
            (
                A::Enviar,
                "Enviar correos nuevos reales a los contactos que puede ver o a otras direcciones.",
            ),
        ],
        needs: &[M::Contactos],
    },
    Info {
        m: M::BuzonLectura,
        label: "Lectura de mensajes",
        group: "Comunicación",
        hint: "Contenido completo y adjuntos de los correos que la persona ve en la bandeja.",
        scoped: false,
        acts: &[
            (
                A::Ver,
                "Abrir y leer el contenido completo de los mensajes.",
            ),
            (A::Descargar, "Descargar los adjuntos de un correo."),
            (
                A::Importar,
                "Guardar adjuntos como documentos del CRM, vinculados a un cliente o proyecto. Pide también «Descargar».",
            ),
            (
                A::Ejecutar,
                "Utilizar la IA sobre el correo: resumir, proponer respuestas y clasificar.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::BuzonPersonal,
        label: "Buzón personal",
        group: "Comunicación",
        hint: "Buzón privado de una persona. Nadie más lo consulta salvo delegación expresa y visible.",
        scoped: false,
        acts: &[(
            A::Ver,
            "Consultar su propio buzón personal y los que otra persona le haya delegado.",
        )],
        needs: &[],
    },
    Info {
        m: M::CorreoRespuestas,
        label: "Respuestas",
        group: "Comunicación",
        hint: "Responder a los correos recibidos dentro de su conversación.",
        scoped: false,
        acts: &[
            (A::Ver, "Preparar respuestas a los correos que puede leer."),
            (A::Enviar, "Enviar respuestas reales."),
        ],
        needs: &[],
    },
    Info {
        m: M::CorreoReenvios,
        label: "Reenvíos",
        group: "Comunicación",
        hint: "Reenviar correos recibidos a otras direcciones, con los adjuntos que puede descargar.",
        scoped: false,
        acts: &[
            (A::Ver, "Preparar el reenvío de un correo que puede leer."),
            (A::Enviar, "Reenviar correos reales a otras direcciones."),
        ],
        needs: &[],
    },
    Info {
        m: M::CorreoProgramado,
        label: "Envíos programados",
        group: "Comunicación",
        hint: "Correos que salen a una fecha y hora elegidas.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver sus envíos programados."),
            (A::Crear, "Programar el envío de un correo."),
            (
                A::Eliminar,
                "Cancelar envíos programados por otras personas.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::CorreoCuentas,
        label: "Cuentas de correo",
        group: "Comunicación",
        hint: "Cuentas conectadas, quién accede a cada buzón, sincronización y firmas.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver las cuentas conectadas y su estado."),
            (
                A::Configurar,
                "Configurar cuentas: nombre, tipo de buzón, accesos y sincronización.",
            ),
            (A::Editar, "Gestionar las firmas de empresa y de cuenta."),
        ],
        needs: &[],
    },
    Info {
        m: M::CorreoReglas,
        label: "Reglas de correo",
        group: "Comunicación",
        hint: "Reglas locales que clasifican el correo entrante.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver las reglas de clasificación."),
            (A::Configurar, "Crear, modificar y desactivar reglas."),
        ],
        needs: &[],
    },
    Info {
        m: M::Whatsapp,
        label: "WhatsApp",
        group: "Comunicación",
        hint: "Conversaciones por el número de WhatsApp de la empresa. Las de un teléfono que no está en ninguna ficha las ve solo quien alcanza toda la empresa.",
        scoped: true,
        acts: &[
            (
                A::Ver,
                "Leer las conversaciones de las fichas que puede ver, y sus archivos.",
            ),
            (
                A::Enviar,
                "Contestar, empezar conversaciones y decir de qué ficha son.",
            ),
            (
                A::Eliminar,
                "Borrar una conversación entera, con sus archivos.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Datos,
        label: "Importación y exportación",
        group: "Administración",
        hint: "Asistente de importación, plantillas, historial de lotes y exportaciones.",
        scoped: false,
        acts: &[
            (A::Ver, "Abrir la sección de datos."),
            (
                A::Importar,
                "Usar el asistente de importación y consultar el historial de lotes. Cada tipo de dato exige además su propio permiso de importar.",
            ),
            (
                A::Exportar,
                "Descargar datos. Cada tipo de dato exige además su propio permiso de exportar.",
            ),
            (A::Restaurar, "Deshacer un lote de importación."),
        ],
        needs: &[],
    },
    Info {
        m: M::Usuarios,
        label: "Usuarios",
        group: "Administración",
        hint: "Personas con acceso al CRM.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver la lista de usuarios y sus datos."),
            (A::Crear, "Crear usuarios e invitarlos."),
            (A::Editar, "Cambiar los datos de un usuario."),
            (A::Archivar, "Suspender y archivar usuarios."),
            (A::Restaurar, "Reactivar usuarios suspendidos."),
            (
                A::Asignar,
                "Cambiar el rol y los permisos de un usuario y reasignar sus registros.",
            ),
            (
                A::Aprobar,
                "Aprobar cambios de usuarios preparados por la IA o por un conector.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Roles,
        label: "Roles",
        group: "Administración",
        hint: "Perfiles de permisos.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver los roles y su matriz de permisos."),
            (A::Crear, "Crear y duplicar roles."),
            (A::Editar, "Cambiar los permisos de un rol."),
            (A::Archivar, "Archivar roles sin usuarios."),
            (A::Restaurar, "Recuperar roles archivados."),
        ],
        needs: &[M::Usuarios],
    },
    Info {
        m: M::Equipos,
        label: "Equipos y departamentos",
        group: "Administración",
        hint: "Organización de las personas en departamentos y equipos.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver departamentos, equipos y sus miembros."),
            (A::Crear, "Crear departamentos y equipos."),
            (
                A::Editar,
                "Cambiar nombre, responsable y color, y el objetivo si ve los importes.",
            ),
            (A::Eliminar, "Eliminar un equipo o departamento."),
            (A::Asignar, "Añadir y quitar miembros."),
        ],
        needs: &[M::Usuarios],
    },
    Info {
        m: M::Seguridad,
        label: "Seguridad",
        group: "Administración",
        hint: "Sesiones abiertas, verificación en dos pasos e invitaciones.",
        scoped: false,
        acts: &[
            (
                A::Ver,
                "Ver sesiones abiertas, estado del doble factor e invitaciones.",
            ),
            (
                A::Configurar,
                "Cerrar sesiones de otras personas, revocar invitaciones y restablecer accesos.",
            ),
        ],
        needs: &[M::Usuarios],
    },
    Info {
        m: M::Auditoria,
        label: "Registro de actividad",
        group: "Administración",
        hint: "Historial de acciones administrativas. No se puede modificar.",
        scoped: false,
        acts: &[
            (A::Ver, "Consultar el registro de actividad."),
            (A::Exportar, "Descargar el registro."),
        ],
        needs: &[],
    },
    Info {
        m: M::Empresa,
        label: "Configuración empresarial",
        group: "Administración",
        hint: "Identidad, datos fiscales y remitente de la empresa.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver los datos de la empresa."),
            (A::Configurar, "Cambiar los datos de la empresa."),
        ],
        needs: &[],
    },
    Info {
        m: M::Integraciones,
        label: "Integraciones",
        group: "Administración",
        hint: "Los avisos del móvil no dependen de este permiso: cada persona activa los suyos.",
        scoped: false,
        acts: &[
            (A::Ver, "Entrar en Ajustes."),
            (
                A::Configurar,
                "Poner el formulario de contacto de la web y avisar a otros programas de lo que pasa en el CRM. Lo demás pide su propio permiso.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Mcp,
        label: "MCP",
        group: "Administración",
        hint: "Conectores de Claude y otras aplicaciones. Un conector nunca puede más que la persona a la que pertenece.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver los conectores y su actividad."),
            (
                A::Configurar,
                "Crear, regenerar y revocar claves y cambiar sus permisos.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Automatizaciones,
        label: "Automatizaciones",
        group: "Administración",
        hint: "Servicios en segundo plano, alertas y límites de consumo de IA.",
        scoped: false,
        acts: &[
            (A::Ver, "Ver el estado de los servicios y las alertas."),
            (
                A::Configurar,
                "Cambiar los límites de consumo de inteligencia artificial.",
            ),
        ],
        needs: &[],
    },
    Info {
        m: M::Copias,
        label: "Copias y restauraciones",
        group: "Administración",
        hint: "Estado de la copia de seguridad diaria. La restauración se hace desde el servidor.",
        scoped: false,
        acts: &[(A::Ver, "Ver el estado de la última copia de seguridad.")],
        needs: &[M::Automatizaciones],
    },
];
impl M {
    pub fn info(self) -> &'static Info {
        &INFO[self as usize]
    }
    pub fn label(self) -> &'static str {
        self.info().label
    }
    pub fn has(self, a: A) -> bool {
        self.info().acts.iter().any(|(x, _)| *x == a)
    }
    pub fn explain(self, a: A) -> &'static str {
        self.info()
            .acts
            .iter()
            .find(|(x, _)| *x == a)
            .map_or("", |(_, text)| text)
    }
}

/// Matriz de permisos: alcance por módulo y acción.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cells(pub [[u8; NA]; NM]);
impl Default for Cells {
    fn default() -> Self {
        Cells([[NONE; NA]; NM])
    }
}
/// Módulos cuyos documentos son importes: donde no llega «Consultar importes» solo se pueden ver.
pub const PRICED: [M; 3] = [M::Presupuestos, M::Facturacion, M::Cobros];
const WITH_MONEY: [A; 8] = [
    A::Crear,
    A::Editar,
    A::Eliminar,
    A::Aprobar,
    A::Descargar,
    A::Importar,
    A::Exportar,
    A::Enviar,
];
impl Cells {
    pub fn get(&self, m: M, a: A) -> u8 {
        self.0[m as usize][a as usize]
    }
    /// Fija una celda, solo si la acción existe en el módulo. Los módulos sin
    /// alcance por registro solo admiten «toda la empresa» o nada.
    pub fn set(&mut self, m: M, a: A, scope: u8) {
        if !m.has(a) {
            return;
        }
        let scope = scope.min(ALL);
        self.0[m as usize][a as usize] = if scope > NONE && !m.info().scoped {
            ALL
        } else {
            scope
        };
    }
    pub fn full() -> Self {
        let mut c = Cells::default();
        for m in MODULES {
            for (a, _) in m.info().acts {
                c.set(*m, *a, ALL)
            }
        }
        c
    }
    /// Aplica las dependencias: sin «Ver» no hay ninguna acción, ninguna acción
    /// alcanza más que «Ver», las que sacan o cambian importes no alcanzan más que
    /// «Consultar importes» y un módulo sin sus módulos necesarios queda sin efecto.
    /// Solo quita permisos, nunca añade.
    pub fn normalized(&self) -> Self {
        let mut c = self.clone();
        for _ in 0..3 {
            for m in MODULES {
                for a in ACTIONS {
                    let top = if m.has(*a) { c.cap(*m, *a).0 } else { NONE };
                    let v = c.get(*m, *a);
                    c.0[*m as usize][*a as usize] = v.min(top);
                }
            }
        }
        c
    }
    /// Hasta dónde puede llegar una celda y el permiso que la limita.
    fn cap(&self, m: M, a: A) -> (u8, (M, A)) {
        let missing = m.info().needs.iter().find(|n| {
            self.get(**n, A::Ver) == NONE
                && !(**n == M::Contactos && self.get(M::Leads, A::Ver) > NONE)
        });
        if let Some(n) = missing {
            return (NONE, (*n, A::Ver));
        }
        let ver = self.get(m, A::Ver);
        let priced = match m {
            // Donde no llegan los importes no se crean, editan ni sacan documentos con ellos.
            _ if PRICED.contains(&m) && WITH_MONEY.contains(&a) => m,
            // El contrato que se descarga o se da a firmar lleva los del presupuesto.
            M::Contratos if matches!(a, A::Descargar | A::Enviar) => M::Presupuestos,
            _ => return (ver, (m, A::Ver)),
        };
        match self.get(priced, A::Importes) {
            money if money < ver => (money, (priced, A::Importes)),
            _ => (ver, (m, A::Ver)),
        }
    }
    /// Lo que pierde esta matriz al normalizarla: cada celda, hasta dónde queda y el permiso que la limita.
    pub fn trimmed(&self) -> Vec<(M, A, u8, (M, A))> {
        let c = self.normalized();
        c.missing(self)
            .into_iter()
            .map(|(m, a)| (m, a, c.get(m, a), c.cap(m, a).1))
            .collect()
    }
    /// Añade lo que falta para que las celdas marcadas tengan efecto: «Ver» en el
    /// propio módulo y en los módulos necesarios. Devuelve lo añadido, para avisar.
    pub fn completed(&self) -> (Self, Vec<(M, A)>) {
        let mut c = self.clone();
        let mut added = vec![];
        for _ in 0..3 {
            for m in MODULES {
                let top = ACTIONS.iter().map(|a| c.get(*m, *a)).max().unwrap_or(NONE);
                if top == NONE {
                    continue;
                }
                if c.get(*m, A::Ver) < top {
                    c.set(*m, A::Ver, top);
                    added.push((*m, A::Ver));
                }
                if PRICED.contains(m)
                    && c.get(*m, A::Importes) == NONE
                    && WITH_MONEY.iter().any(|a| c.get(*m, *a) > NONE)
                {
                    c.set(*m, A::Importes, top);
                    added.push((*m, A::Importes));
                }
                for n in m.info().needs {
                    let leads = *n == M::Contactos && c.get(M::Leads, A::Ver) > NONE;
                    if c.get(*n, A::Ver) == NONE && !leads {
                        c.set(*n, A::Ver, if n.info().scoped { top } else { ALL });
                        added.push((*n, A::Ver));
                    }
                }
            }
        }
        added.sort();
        added.dedup();
        (c, added)
    }
    /// Verdadero si esta matriz concede todo lo que concede `other`.
    pub fn covers(&self, other: &Cells) -> bool {
        MODULES.iter().all(|m| {
            ACTIONS
                .iter()
                .all(|a| self.get(*m, *a) >= other.get(*m, *a))
        })
    }
    /// Lo que concede `other` y esta matriz no.
    pub fn missing(&self, other: &Cells) -> Vec<(M, A)> {
        let mut out = vec![];
        for m in MODULES {
            for a in ACTIONS {
                if self.get(*m, *a) < other.get(*m, *a) {
                    out.push((*m, *a))
                }
            }
        }
        out
    }
    /// Intersección celda a celda.
    pub fn meet(&self, other: &Cells) -> Cells {
        let mut c = Cells::default();
        for m in MODULES {
            for a in ACTIONS {
                c.0[*m as usize][*a as usize] = self.get(*m, *a).min(other.get(*m, *a))
            }
        }
        c
    }
    pub fn to_map(&self) -> BTreeMap<String, BTreeMap<String, u8>> {
        let mut out = BTreeMap::new();
        for m in MODULES {
            let row: BTreeMap<String, u8> = ACTIONS
                .iter()
                .filter(|a| self.get(*m, **a) > NONE)
                .map(|a| (a.key().to_owned(), self.get(*m, *a)))
                .collect();
            if !row.is_empty() {
                out.insert(m.key().to_owned(), row);
            }
        }
        out
    }
    pub fn from_map(map: &BTreeMap<String, BTreeMap<String, u8>>) -> Self {
        let mut c = Cells::default();
        for (mk, row) in map {
            let Some(m) = M::parse(mk) else { continue };
            for (ak, scope) in row {
                if let Some(a) = A::parse(ak) {
                    c.set(m, a, *scope)
                }
            }
        }
        c
    }
    /// Resumen legible de las diferencias entre dos matrices, para la auditoría.
    pub fn diff(before: &Cells, after: &Cells) -> (String, String) {
        let mut was = vec![];
        let mut now = vec![];
        for m in MODULES {
            for a in ACTIONS {
                let (b, n) = (before.get(*m, *a), after.get(*m, *a));
                if b != n {
                    let name = format!("{} · {}", m.label(), a.short());
                    was.push(format!("{name}: {}", scope_label(b)));
                    now.push(format!("{name}: {}", scope_label(n)));
                }
            }
        }
        (was.join("; "), now.join("; "))
    }
}

/// Permisos efectivos de una persona en un momento dado.
#[derive(Clone, Debug, Default)]
pub struct Grant {
    pub id: u64,
    pub login: String,
    pub name: String,
    pub role: String,
    pub role_name: String,
    pub owner: bool,
    pub cells: Cells,
    /// Campos sensibles ocultos (bits de `Field`).
    pub hidden: u8,
    /// Identidades cuyos registros cuentan como «su equipo» y «su departamento».
    pub team: BTreeSet<String>,
    pub dept: BTreeSet<String>,
    /// Nombre de quien mira en modo de vista previa. Con vista previa no hay escrituras.
    pub preview: Option<String>,
    /// Permisos efectivos del observador, solo durante la vista previa.
    pub observer: Option<Box<Grant>>,
}
impl Grant {
    pub fn scope(&self, m: M, a: A) -> u8 {
        self.cells.get(m, a)
    }
    pub fn can(&self, m: M, a: A) -> bool {
        self.scope(m, a) > NONE
    }
    /// La misma persona, con los ojos puestos solo en lo suyo: lo que lleva y lo que comparten con ella.
    pub fn narrowed(&self) -> Self {
        let mut who = self.clone();
        for scope in who.cells.0.iter_mut().flatten() {
            *scope = (*scope).min(SHARED)
        }
        who
    }
    /// ¿Alcanza el permiso a un registro de `person`, compartido con `shared`?
    pub fn reaches(&self, m: M, a: A, person: &str, shared: &[String]) -> bool {
        if self
            .observer
            .as_ref()
            .is_some_and(|g| !g.reaches(m, a, person, shared))
        {
            return false;
        }
        let level = self.scope(m, a);
        let mine = !self.login.is_empty() && person == self.login;
        match level {
            NONE => false,
            ALL => true,
            OWN => mine,
            _ if mine || shared.iter().any(|s| *s == self.login) => true,
            SHARED => false,
            TEAM => self.team.contains(person),
            _ => self.team.contains(person) || self.dept.contains(person),
        }
    }
    /// Los informes de agentes programados agregan la empresa entera, incluido el objetivo del mes,
    /// que es del centro de mando.
    pub fn company_reports(&self) -> bool {
        self.hidden == 0
            && [
                M::Contactos,
                M::Leads,
                M::Facturacion,
                M::Cobros,
                M::Presupuestos,
                M::Contratos,
                M::Seguimientos,
                M::Buzon,
                M::BuzonLectura,
                M::Catalogo,
            ]
            .into_iter()
            .all(|m| self.scope(m, A::Ver) == ALL)
            && PRICED.iter().all(|&m| self.scope(m, A::Importes) == ALL)
            && self.can(M::Mando, A::Importes)
    }
    pub fn shows(&self, f: Field) -> bool {
        self.hidden & f.bit() == 0
    }
}

/// Plantillas de rol. `id` es estable: se guarda en cada usuario.
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub hint: &'static str,
    pub home: &'static str,
    rows: &'static [(M, &'static str, u8)],
    hidden: &'static [Field],
}
pub const OWNER: &str = "propietario";
pub const ADMIN: &str = "administrador";
pub const SALES: &str = "comercial";
pub const CUSTOM: &str = "personalizado";
/// Cada fila: módulo, acciones (una letra por acción) y alcance.
/// V ver · C crear · E editar · X eliminar · A archivar · R restaurar · S asignar ·
/// P aprobar · N enviar · D descargar · I importar · O exportar · J ejecutar ·
/// G configurar · F informes · M importes
pub const TEMPLATES: [Template; 12] = [
    Template {
        id: OWNER,
        name: "Propietario",
        hint: "Control total de la empresa, los usuarios, la facturación, la seguridad y la configuración. No se puede modificar ni retirar al último propietario.",
        home: "Centro de mando completo",
        rows: &[],
        hidden: &[],
    },
    Template {
        id: ADMIN,
        name: "Administrador",
        hint: "Gestiona usuarios, roles, equipos y la configuración operativa. No puede tocar la cuenta del propietario, hacerse propietario ni conceder más de lo que él mismo tiene.",
        home: "Centro de mando completo",
        rows: &[],
        hidden: &[],
    },
    Template {
        id: "director-comercial",
        name: "Director comercial",
        hint: "Ve y dirige toda la actividad comercial: clientes, oportunidades, presupuestos, contratos y resultados del equipo. Consulta la facturación sin modificarla.",
        home: "Centro de mando comercial",
        rows: &[
            (M::Mando, "VM", ALL),
            (M::Agenda, "V", ALL),
            (M::Revision, "VP", ALL),
            (M::Leads, "VCEASIO", ALL),
            (M::Contactos, "VEARSIO", ALL),
            (M::Oportunidades, "VCEIOM", ALL),
            (M::Seguimientos, "VCEXIO", ALL),
            (M::Presupuestos, "VCEPDOM", ALL),
            (M::Contratos, "VCEPND", ALL),
            (M::Catalogo, "V", ALL),
            (M::Tarifas, "VO", ALL),
            (M::Proyectos, "VO", ALL),
            (M::Tablero, "V", ALL),
            (M::Calendario, "V", ALL),
            (M::Gantt, "V", ALL),
            (M::Tareas, "V", ALL),
            (M::Documentos, "VCD", ALL),
            (M::Facturacion, "VM", ALL),
            (M::Cobros, "VM", ALL),
            (M::Vencimientos, "V", ALL),
            (M::Informes, "VFM", ALL),
            (M::Asistente, "V", ALL),
            (M::Buzon, "VEARSCO", ALL),
            (M::Correo, "VN", ALL),
            (M::BuzonLectura, "VDIJ", ALL),
            (M::BuzonPersonal, "V", ALL),
            (M::CorreoRespuestas, "VN", ALL),
            (M::CorreoReenvios, "VN", ALL),
            (M::CorreoProgramado, "VC", ALL),
            (M::CorreoCuentas, "V", ALL),
            (M::CorreoReglas, "V", ALL),
            (M::Whatsapp, "VNX", ALL),
            (M::Datos, "VIO", ALL),
            (M::Usuarios, "V", ALL),
            (M::Equipos, "V", ALL),
        ],
        hidden: &[],
    },
    Template {
        id: SALES,
        name: "Comercial",
        hint: "Trabaja sus propios leads, clientes, oportunidades, seguimientos, presupuestos y contratos. No ve los de otras personas ni la facturación.",
        home: "Sus fichas, su agenda y lo que espera respuesta",
        rows: &[
            (M::Agenda, "V", ALL),
            (M::Revision, "VP", ALL),
            (M::Leads, "VCEAO", OWN),
            (M::Contactos, "VEARO", OWN),
            (M::Oportunidades, "VCEOM", OWN),
            (M::Seguimientos, "VCEXO", OWN),
            (M::Presupuestos, "VCEPDOM", OWN),
            (M::Contratos, "VCEPD", OWN),
            (M::Tarifas, "VO", ALL),
            (M::Proyectos, "VCEO", OWN),
            (M::Tablero, "V", ALL),
            (M::Calendario, "V", ALL),
            (M::Gantt, "V", ALL),
            (M::Tareas, "VCE", ALL),
            (M::Documentos, "VCD", ALL),
            (M::Informes, "VM", ALL),
            (M::Asistente, "V", ALL),
            (M::Correo, "VN", ALL),
            // El buzón personal no viene con el rol: se concede a quien se le asigna uno.
            (M::CorreoRespuestas, "VN", ALL),
            (M::CorreoReenvios, "VN", ALL),
            (M::CorreoProgramado, "VC", ALL),
            (M::Whatsapp, "VN", OWN),
            (M::Datos, "VO", ALL),
        ],
        hidden: &[],
    },
    Template {
        id: "facturacion",
        name: "Facturación",
        hint: "Prepara fichas fiscales, registra facturas, rectificativas, cobros y vencimientos, y consulta clientes y presupuestos. Las reglas fiscales del CRM se aplican igual para este perfil.",
        home: "Facturas por registrar, cobros y vencimientos",
        rows: &[
            (M::Contactos, "V", ALL),
            (M::Presupuestos, "VDM", ALL),
            (M::Contratos, "VD", ALL),
            (M::Catalogo, "V", ALL),
            (M::Tarifas, "V", ALL),
            (M::Documentos, "VCD", ALL),
            (M::Facturacion, "VCEPXDIOM", ALL),
            (M::Rectificativas, "VCD", ALL),
            (M::Cobros, "VCEM", ALL),
            (M::Vencimientos, "VE", ALL),
            (M::Informes, "VFM", ALL),
            (M::Asistente, "V", ALL),
            (M::Datos, "VIO", ALL),
        ],
        hidden: &[],
    },
    Template {
        id: "contabilidad",
        name: "Contabilidad",
        hint: "Consulta facturas, cobros, vencimientos e informes financieros y puede descargarlos. No modifica nada.",
        home: "Facturación del mes, cobros y vencimientos",
        rows: &[
            (M::Contactos, "V", ALL),
            (M::Documentos, "VD", ALL),
            (M::Facturacion, "VDOM", ALL),
            (M::Rectificativas, "VD", ALL),
            (M::Cobros, "VM", ALL),
            (M::Vencimientos, "V", ALL),
            (M::Informes, "VFM", ALL),
            (M::Datos, "VO", ALL),
        ],
        hidden: &[Field::Notas],
    },
    Template {
        id: "responsable-proyectos",
        name: "Responsable de proyectos",
        hint: "Planifica y reparte los proyectos de toda la empresa: tablero, calendario, Gantt, tareas, archivos y costes. Consulta los clientes sin datos fiscales.",
        home: "Proyectos activos, retrasos y próximas entregas",
        rows: &[
            (M::Contactos, "V", ALL),
            (M::Proyectos, "VCEARSIOM", ALL),
            (M::Tablero, "VG", ALL),
            (M::Calendario, "V", ALL),
            (M::Gantt, "V", ALL),
            (M::Tareas, "VCE", ALL),
            (M::Documentos, "VCD", ALL),
            (M::Asistente, "V", ALL),
            (M::Datos, "VIO", ALL),
            (M::Usuarios, "V", ALL),
            (M::Equipos, "V", ALL),
        ],
        hidden: &[Field::Fiscal],
    },
    Template {
        id: "trabajador",
        name: "Trabajador",
        hint: "Ve los proyectos que tiene asignados, completa sus tareas y descarga los archivos del proyecto. Sin importes, clientes ni facturación.",
        home: "Sus proyectos y tareas",
        rows: &[
            (M::Proyectos, "VE", OWN),
            (M::Tablero, "V", ALL),
            (M::Calendario, "V", ALL),
            (M::Gantt, "V", ALL),
            (M::Tareas, "VCE", ALL),
            (M::Documentos, "VCD", ALL),
        ],
        hidden: &[Field::Fiscal, Field::Notas],
    },
    Template {
        id: "atencion-cliente",
        name: "Atención al cliente",
        hint: "Atiende a los clientes: consulta sus fichas, anota, programa seguimientos, responde correos y ve el estado de proyectos y presupuestos, sin importes.",
        home: "Agenda, propuestas por revisar y clientes recientes",
        rows: &[
            (M::Agenda, "V", ALL),
            (M::Revision, "VP", ALL),
            (M::Contactos, "VE", ALL),
            (M::Seguimientos, "VCE", ALL),
            (M::Presupuestos, "V", ALL),
            (M::Tarifas, "V", ALL),
            (M::Proyectos, "V", ALL),
            (M::Tablero, "V", ALL),
            (M::Calendario, "V", ALL),
            (M::Tareas, "V", ALL),
            (M::Documentos, "VD", ALL),
            (M::Asistente, "V", ALL),
            (M::Buzon, "VEARS", ALL),
            (M::Correo, "VN", ALL),
            (M::BuzonLectura, "VD", ALL),
            (M::BuzonPersonal, "V", ALL),
            (M::CorreoRespuestas, "VN", ALL),
            (M::Whatsapp, "VN", ALL),
        ],
        hidden: &[Field::Fiscal],
    },
    Template {
        id: "marketing",
        name: "Marketing",
        hint: "Gestiona leads y consulta resultados comerciales. Enviar correos y exportar datos son permisos aparte que vienen desactivados.",
        home: "Leads recientes",
        rows: &[
            (M::Leads, "VCEI", ALL),
            (M::Contactos, "V", ALL),
            (M::Oportunidades, "V", ALL),
            (M::Informes, "V", ALL),
            (M::Asistente, "V", ALL),
            (M::Correo, "V", ALL),
            (M::Datos, "VI", ALL),
        ],
        hidden: &[Field::Fiscal],
    },
    Template {
        id: "solo-lectura",
        name: "Solo lectura",
        hint: "Consulta la actividad comercial y los proyectos sin poder cambiar, enviar, descargar ni exportar nada.",
        home: "Resumen de fichas, agenda y proyectos",
        rows: &[
            (M::Agenda, "V", ALL),
            (M::Leads, "V", ALL),
            (M::Contactos, "V", ALL),
            (M::Oportunidades, "VM", ALL),
            (M::Seguimientos, "V", ALL),
            (M::Presupuestos, "VM", ALL),
            (M::Contratos, "V", ALL),
            (M::Tarifas, "V", ALL),
            (M::Proyectos, "V", ALL),
            (M::Tablero, "V", ALL),
            (M::Calendario, "V", ALL),
            (M::Gantt, "V", ALL),
            (M::Tareas, "V", ALL),
            (M::Documentos, "V", ALL),
            (M::Informes, "VM", ALL),
        ],
        hidden: &[],
    },
    Template {
        id: CUSTOM,
        name: "Personalizado",
        hint: "Punto de partida vacío para componer un perfil a medida. Duplícalo y marca solo lo necesario.",
        home: "Inicio básico",
        rows: &[],
        hidden: &[],
    },
];
impl Template {
    pub fn find(id: &str) -> Option<&'static Template> {
        TEMPLATES.iter().find(|t| t.id == id)
    }
    pub fn cells(&self) -> Cells {
        if self.id == OWNER || self.id == ADMIN {
            return Cells::full();
        }
        let mut c = Cells::default();
        for (m, letters, scope) in self.rows {
            for a in ACTIONS {
                if letters.contains(a.letter()) {
                    c.set(*m, *a, *scope)
                }
            }
        }
        c
    }
    pub fn hidden(&self) -> u8 {
        self.hidden.iter().fold(0, |acc, f| acc | f.bit())
    }
}

/// Lo que exige una ruta antes de llegar a su manejador.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    /// Cualquier persona con sesión.
    Open,
    /// Basta uno de los permisos.
    Any(&'static [(M, A)]),
    /// Hacen falta todos.
    All(&'static [(M, A)]),
}
struct Rule {
    post: bool,
    path: &'static str,
    need: Need,
    /// Módulo cuyos importes se muestran en la página.
    money: M,
}
const fn get(path: &'static str, need: Need, money: M) -> Rule {
    Rule {
        post: false,
        path,
        need,
        money,
    }
}
const fn post(path: &'static str, need: Need, money: M) -> Rule {
    Rule {
        post: true,
        path,
        need,
        money,
    }
}
const CONTACT: Need = Need::Any(&[(M::Contactos, A::Ver), (M::Leads, A::Ver)]);
/// Quien ve alguna bandeja: buzones compartidos o su buzón personal. Cada manejador
/// comprueba después la cuenta, el mensaje y la acción concreta.
const MAIL: Need = Need::Any(&[(M::Buzon, A::Ver), (M::BuzonPersonal, A::Ver)]);
const WRITE: Need = Need::Any(&[
    (M::Correo, A::Ver),
    (M::CorreoRespuestas, A::Ver),
    (M::CorreoReenvios, A::Ver),
]);
const SEND: Need = Need::Any(&[
    (M::Correo, A::Enviar),
    (M::CorreoRespuestas, A::Enviar),
    (M::CorreoReenvios, A::Enviar),
]);
/// Quien pone el formulario de la web y los avisos a otros programas.
const CONNECT: Need = Need::Any(&[(M::Integraciones, A::Configurar)]);
/// Quien ve conversaciones de WhatsApp.
const CHAT: Need = Need::Any(&[(M::Whatsapp, A::Ver)]);
/// Quien ve la agenda.
const AGENDA: Need = Need::Any(&[(M::Agenda, A::Ver)]);
const MAILBOX: Need = Need::Any(&[(M::CorreoCuentas, A::Configurar), (M::Buzon, A::Configurar)]);
const RETIRE: Need = Need::Any(&[
    (M::CorreoCuentas, A::Configurar),
    (M::Buzon, A::Configurar),
    (M::BuzonPersonal, A::Ver),
]);
const TEAM_ANY: Need = Need::Any(&[
    (M::Usuarios, A::Ver),
    (M::Roles, A::Ver),
    (M::Equipos, A::Ver),
    (M::Seguridad, A::Ver),
    (M::Auditoria, A::Ver),
]);
const START: Need = Need::Any(&[(M::Empresa, A::Configurar)]);
/// Los datos de ejemplo tocan contactos, catálogo, proyectos y facturas a la vez.
const SAMPLE: Need = Need::All(&[(M::Datos, A::Importar), (M::Empresa, A::Configurar)]);
/// Tabla central de rutas de la interfaz. `*` vale por un segmento.
/// Una ruta que no esté aquí se deniega a todo el mundo.
const RULES: &[Rule] = &[
    get("/crm", Need::Open, M::Mando),
    get("/crm/app/*", Need::Open, M::Mando),
    get("/crm/font", Need::Open, M::Mando),
    get("/crm/acceso", Need::Open, M::Mando),
    post("/crm/acceso", Need::Open, M::Mando),
    post("/crm/salir", Need::Open, M::Mando),
    post("/crm/apariencia", Need::Open, M::Mando),
    get("/crm/unirse", Need::Open, M::Mando),
    get("/crm/unirse/*", Need::Open, M::Mando),
    post("/crm/unirse/*", Need::Open, M::Mando),
    post("/crm/cuenta/foto", Need::Open, M::Mando),
    get("/crm/cuenta", Need::Open, M::Mando),
    post("/crm/cuenta/acceso", Need::Open, M::Mando),
    post("/crm/cuenta", Need::Open, M::Mando),
    get("/crm/cuenta/movil", Need::Open, M::Mando),
    post("/crm/cuenta/movil", Need::Open, M::Mando),
    // Cuánto ve cada persona lo elige ella; lo que propone la instalación, quien configura la empresa.
    get("/crm/ayuda", Need::Open, M::Mando),
    get("/crm/ayuda/*", Need::Open, M::Mando),
    post("/crm/ayuda", Need::Open, M::Mando),
    get("/crm/nivel", Need::Open, M::Mando),
    post("/crm/nivel", Need::Open, M::Mando),
    get("/crm/avatar/*", Need::Open, M::Mando),
    get("/crm/contactos", CONTACT, M::Presupuestos),
    get("/crm/agenda", AGENDA, M::Mando),
    get(
        "/crm/agenda/nueva",
        Need::All(&[(M::Agenda, A::Ver), (M::Seguimientos, A::Crear)]),
        M::Mando,
    ),
    get("/crm/agenda/calendario", AGENDA, M::Mando),
    post("/crm/agenda/calendario", AGENDA, M::Mando),
    get("/crm/agenda/google", AGENDA, M::Mando),
    post("/crm/agenda/google", AGENDA, M::Mando),
    get("/crm/f/*", CONTACT, M::Presupuestos),
    // El manejador exige además ser la persona propietaria.
    get("/crm/f/*/borrar", START, M::Presupuestos),
    post("/crm/f/*/borrar", START, M::Presupuestos),
    get(
        "/crm/p/*/*",
        Need::Any(&[(M::Presupuestos, A::Ver)]),
        M::Presupuestos,
    ),
    get(
        "/crm/pdf/*/*",
        Need::All(&[
            (M::Presupuestos, A::Descargar),
            (M::Presupuestos, A::Importes),
        ]),
        M::Presupuestos,
    ),
    get(
        "/crm/contrato/*/*",
        Need::Any(&[(M::Contratos, A::Descargar)]),
        M::Presupuestos,
    ),
    get(
        "/crm/correo/*/*",
        Need::All(&[
            (M::Correo, A::Ver),
            (M::Presupuestos, A::Descargar),
            (M::Presupuestos, A::Importes),
        ]),
        M::Presupuestos,
    ),
    post(
        "/crm/importar/*",
        Need::Any(&[(M::Documentos, A::Crear)]),
        M::Mando,
    ),
    // Cada operación de la ficha se autoriza en `change`.
    post("/crm/guardar", Need::Open, M::Presupuestos),
    get(
        "/crm/catalogo",
        Need::Any(&[(M::Catalogo, A::Ver), (M::Tarifas, A::Ver)]),
        M::Tarifas,
    ),
    get(
        "/crm/tablero",
        Need::Any(&[(M::Oportunidades, A::Ver)]),
        M::Presupuestos,
    ),
    get(
        "/crm/informe",
        Need::Any(&[(M::Informes, A::Ver)]),
        M::Informes,
    ),
    get(
        "/crm/revisar",
        Need::Any(&[(M::Revision, A::Ver)]),
        M::Mando,
    ),
    get(
        "/crm/documentos",
        Need::Any(&[(M::Presupuestos, A::Ver)]),
        M::Presupuestos,
    ),
    get(
        "/crm/contratos",
        Need::Any(&[(M::Contratos, A::Ver)]),
        M::Presupuestos,
    ),
    get(
        "/crm/borrador/*/*",
        Need::All(&[
            (M::Facturacion, A::Descargar),
            (M::Facturacion, A::Importes),
        ]),
        M::Facturacion,
    ),
    get(
        "/crm/proyectos",
        Need::Any(&[(M::Proyectos, A::Ver)]),
        M::Proyectos,
    ),
    // Cada operación del proyecto se autoriza en `kanban::apply`.
    post(
        "/crm/proyectos",
        Need::Any(&[(M::Proyectos, A::Ver)]),
        M::Proyectos,
    ),
    post(
        "/crm/proyectos/*/adjuntar/*",
        Need::All(&[(M::Proyectos, A::Editar), (M::Documentos, A::Crear)]),
        M::Proyectos,
    ),
    get(
        "/crm/proyectos/*/archivo/*",
        Need::All(&[(M::Proyectos, A::Ver), (M::Documentos, A::Descargar)]),
        M::Proyectos,
    ),
    get(
        "/crm/cobros",
        Need::Any(&[(M::Cobros, A::Ver), (M::Facturacion, A::Ver)]),
        M::Facturacion,
    ),
    post(
        "/crm/cobros",
        Need::Any(&[(M::Cobros, A::Crear)]),
        M::Cobros,
    ),
    get(
        "/crm/facturas/*",
        Need::Any(&[(M::Facturacion, A::Ver)]),
        M::Facturacion,
    ),
    // Borrador, registro y rectificativa se autorizan por operación en `facturas::apply`.
    post(
        "/crm/facturas/*",
        Need::Any(&[(M::Facturacion, A::Ver)]),
        M::Facturacion,
    ),
    get(
        "/crm/facturas/*/pdf/*",
        Need::Any(&[
            (M::Facturacion, A::Descargar),
            (M::Rectificativas, A::Descargar),
        ]),
        M::Facturacion,
    ),
    post(
        "/crm/facturas/*/pdf/*",
        Need::All(&[(M::Facturacion, A::Editar), (M::Documentos, A::Crear)]),
        M::Facturacion,
    ),
    get(
        "/crm/facturas.csv",
        Need::All(&[(M::Facturacion, A::Exportar), (M::Facturacion, A::Importes)]),
        M::Facturacion,
    ),
    get(
        "/crm/historico",
        Need::Any(&[(M::Facturacion, A::Ver)]),
        M::Facturacion,
    ),
    get("/crm/whatsapp", CHAT, M::Mando),
    post(
        "/crm/whatsapp",
        Need::Any(&[(M::Whatsapp, A::Enviar)]),
        M::Mando,
    ),
    // Cada operación de la conversación comprueba además su ficha y su permiso.
    get("/crm/whatsapp/*", CHAT, M::Mando),
    post("/crm/whatsapp/*", CHAT, M::Mando),
    get("/crm/whatsapp/*/*", CHAT, M::Mando),
    post(
        "/crm/whatsapp/*/archivo",
        Need::Any(&[(M::Whatsapp, A::Enviar)]),
        M::Mando,
    ),
    get("/crm/mando", Need::Any(&[(M::Mando, A::Ver)]), M::Mando),
    // Cada operación del panel se autoriza en `dashboard::apply`.
    post("/crm/mando", Need::Open, M::Mando),
    get(
        "/crm/ajustes",
        Need::Any(&[
            (M::Empresa, A::Ver),
            (M::Usuarios, A::Ver),
            (M::Roles, A::Ver),
            (M::Equipos, A::Ver),
            (M::Seguridad, A::Ver),
            (M::Auditoria, A::Ver),
            (M::Mando, A::Configurar),
            (M::Catalogo, A::Ver),
            (M::Integraciones, A::Ver),
            (M::Datos, A::Importar),
            (M::Agentes, A::Ver),
            (M::Buzon, A::Configurar),
            (M::CorreoCuentas, A::Ver),
            (M::CorreoReglas, A::Ver),
            (M::Mcp, A::Ver),
            (M::Automatizaciones, A::Ver),
        ]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/empresa",
        Need::Any(&[(M::Empresa, A::Ver)]),
        M::Mando,
    ),
    post(
        "/crm/ajustes/empresa",
        Need::Any(&[(M::Empresa, A::Configurar)]),
        M::Mando,
    ),
    // En una copia está todo: las pantallas comprueban además que quien las abre tenga la propiedad.
    get(
        "/crm/ajustes/copias",
        Need::Any(&[(M::Seguridad, A::Configurar)]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/copias/*",
        Need::Any(&[(M::Seguridad, A::Configurar)]),
        M::Mando,
    ),
    post(
        "/crm/ajustes/copias",
        Need::Any(&[(M::Seguridad, A::Configurar)]),
        M::Mando,
    ),
    // Los pasos de la puesta en marcha. Cada uno comprueba además lo que toca.
    get("/crm/estreno", START, M::Mando),
    get("/crm/estreno/*", START, M::Mando),
    post("/crm/estreno/*", START, M::Mando),
    get(
        "/crm/ajustes/objetivo",
        Need::Any(&[(M::Mando, A::Configurar)]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/automatizaciones",
        Need::Any(&[(M::Automatizaciones, A::Ver)]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/control",
        Need::Any(&[(M::Automatizaciones, A::Ver)]),
        M::Automatizaciones,
    ),
    post(
        "/crm/ajustes/control",
        Need::Any(&[(M::Automatizaciones, A::Configurar)]),
        M::Automatizaciones,
    ),
    get(
        "/crm/ajustes/correo",
        Need::Any(&[(M::Buzon, A::Configurar), (M::CorreoCuentas, A::Ver)]),
        M::Mando,
    ),
    post(
        "/crm/ajustes/correo",
        Need::Any(&[
            (M::CorreoCuentas, A::Configurar),
            (M::CorreoCuentas, A::Editar),
            (M::Buzon, A::Configurar),
        ]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/correo/cuenta/*",
        Need::Any(&[(M::Buzon, A::Configurar), (M::CorreoCuentas, A::Ver)]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/correo/reglas",
        Need::Any(&[(M::CorreoReglas, A::Ver)]),
        M::Mando,
    ),
    post(
        "/crm/ajustes/correo/reglas",
        Need::Any(&[(M::CorreoReglas, A::Configurar)]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/correo/progreso",
        Need::Any(&[(M::Buzon, A::Configurar), (M::CorreoCuentas, A::Ver)]),
        M::Mando,
    ),
    get("/crm/ajustes/correo/conectar", MAILBOX, M::Mando),
    post("/crm/ajustes/correo/conectar", MAILBOX, M::Mando),
    // Quien administra o el titular de un buzón personal; lo decide `retire::may_wipe`.
    get("/crm/ajustes/correo/retirar/*", RETIRE, M::Mando),
    post("/crm/ajustes/correo/retirar/*", RETIRE, M::Mando),
    // Cada categoría del centro comprueba además su propio permiso.
    get(
        "/crm/ajustes/integraciones",
        Need::Any(&[
            (M::CorreoCuentas, A::Ver),
            (M::Buzon, A::Configurar),
            (M::Agentes, A::Configurar),
            (M::Mcp, A::Ver),
            (M::Integraciones, A::Configurar),
        ]),
        M::Mando,
    ),
    get("/crm/ajustes/formulario", CONNECT, M::Mando),
    post("/crm/ajustes/formulario", CONNECT, M::Mando),
    get("/crm/ajustes/avisar", CONNECT, M::Mando),
    post("/crm/ajustes/avisar", CONNECT, M::Mando),
    get("/crm/ajustes/whatsapp", CONNECT, M::Mando),
    post("/crm/ajustes/whatsapp", CONNECT, M::Mando),
    post("/crm/ajustes/integraciones", MAILBOX, M::Mando),
    get("/crm/ajustes/integraciones/retorno", MAILBOX, M::Mando),
    post("/crm/ajustes/integraciones/retorno", MAILBOX, M::Mando),
    // La aplicación de Google o de Microsoft con la que se conectan las cuentas.
    get("/crm/ajustes/integraciones/*", MAILBOX, M::Mando),
    post("/crm/ajustes/integraciones/*", MAILBOX, M::Mando),
    get(
        "/crm/ajustes/ia",
        Need::Any(&[(M::Agentes, A::Ver)]),
        M::Mando,
    ),
    post(
        "/crm/ajustes/ia",
        Need::Any(&[(M::Agentes, A::Configurar)]),
        M::Mando,
    ),
    get(
        "/crm/ajustes/ia/conectar",
        Need::Any(&[(M::Agentes, A::Ver)]),
        M::Mando,
    ),
    post(
        "/crm/ajustes/ia/conectar",
        Need::Any(&[(M::Agentes, A::Configurar)]),
        M::Mando,
    ),
    // Vuelven aquí el correo y el calendario de cada persona. No hace nada: quien canjea es el formulario.
    get("/crm/ajustes/correo/google/retorno", Need::Open, M::Mando),
    post("/crm/ajustes/correo/google", MAILBOX, M::Mando),
    get("/crm/buzon", MAIL, M::Mando),
    get("/crm/buzon/lista", MAIL, M::Mando),
    get("/crm/buzon/estado", MAIL, M::Mando),
    get("/crm/buzon/m/*", MAIL, M::Mando),
    get("/crm/buzon/m/*/marco", MAIL, M::Mando),
    get("/crm/buzon/m/*/imprimir", MAIL, M::Mando),
    get(
        "/crm/buzon/m/*/a/*",
        Need::Any(&[(M::BuzonLectura, A::Descargar), (M::BuzonPersonal, A::Ver)]),
        M::Mando,
    ),
    get("/crm/buzon/m/*/i/*", MAIL, M::Mando),
    get(
        "/crm/buzon/m/*/original",
        Need::Any(&[(M::Buzon, A::Exportar), (M::BuzonPersonal, A::Ver)]),
        M::Mando,
    ),
    get(
        "/crm/buzon/exportar",
        Need::Any(&[(M::Buzon, A::Exportar)]),
        M::Mando,
    ),
    post("/crm/buzon/accion", MAIL, M::Mando),
    get("/crm/buzon/preferencias", MAIL, M::Mando),
    post("/crm/buzon/preferencias", MAIL, M::Mando),
    post("/crm/buzon/sincronizar", MAIL, M::Mando),
    post("/crm/buzon/crm", MAIL, M::Mando),
    post("/crm/buzon/busqueda", MAIL, M::Mando),
    post(
        "/crm/buzon/ia",
        Need::Any(&[(M::BuzonLectura, A::Ejecutar)]),
        M::Mando,
    ),
    get("/crm/buzon/redactar", WRITE, M::Mando),
    get("/crm/buzon/salida", WRITE, M::Mando),
    get("/crm/buzon/salida/*/a/*", WRITE, M::Mando),
    get("/crm/buzon/destinatarios", WRITE, M::Mando),
    post("/crm/buzon/borrador", WRITE, M::Mando),
    post("/crm/buzon/borrador/adjunto", WRITE, M::Mando),
    post("/crm/buzon/enviar", SEND, M::Mando),
    post("/crm/buzon/salida/*", WRITE, M::Mando),
    post("/crm/buzon/devueltos", WRITE, M::Mando),
    get(
        "/crm/equipo-ia",
        Need::Any(&[(M::Agentes, A::Informes)]),
        M::Mando,
    ),
    get("/crm/agentes", Need::Any(&[(M::Agentes, A::Ver)]), M::Mando),
    // Cada operación se autoriza en `bots::pages::update`.
    post("/crm/agentes", Need::Any(&[(M::Agentes, A::Ver)]), M::Mando),
    get(
        "/crm/chat",
        Need::Any(&[(M::Asistente, A::Ver)]),
        M::Presupuestos,
    ),
    post(
        "/crm/chat",
        Need::Any(&[(M::Asistente, A::Ver)]),
        M::Presupuestos,
    ),
    get("/crm/ajustes/mcp", Need::Any(&[(M::Mcp, A::Ver)]), M::Mando),
    post(
        "/crm/ajustes/mcp",
        Need::Any(&[(M::Mcp, A::Configurar)]),
        M::Mando,
    ),
    // Cada persona gestiona los avisos de sus dispositivos, y nada más.
    get("/crm/ajustes/iphone", Need::Open, M::Mando),
    post("/crm/ajustes/iphone", Need::Open, M::Mando),
    post(
        "/crm/invitar/*/*",
        Need::Any(&[(M::Contratos, A::Enviar)]),
        M::Mando,
    ),
    // Importación y exportación
    get("/crm/datos", Need::Any(&[(M::Datos, A::Ver)]), M::Mando),
    get("/crm/datos/ejemplo", SAMPLE, M::Mando),
    post("/crm/datos/ejemplo", SAMPLE, M::Mando),
    get(
        "/crm/datos/importar",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Mando,
    ),
    post(
        "/crm/datos/importar",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Mando,
    ),
    get(
        "/crm/datos/i/*/*",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Datos,
    ),
    post(
        "/crm/datos/i/*/*",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Datos,
    ),
    get(
        "/crm/datos/i/*/fila/*",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Datos,
    ),
    get(
        "/crm/datos/historial",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Mando,
    ),
    post(
        "/crm/datos/configuracion",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Mando,
    ),
    get(
        "/crm/datos/lote/*",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Datos,
    ),
    get(
        "/crm/datos/lote/*/deshacer",
        Need::Any(&[(M::Datos, A::Restaurar)]),
        M::Datos,
    ),
    post(
        "/crm/datos/lote/*/deshacer",
        Need::Any(&[(M::Datos, A::Restaurar)]),
        M::Datos,
    ),
    get(
        "/crm/datos/lote/*/*",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Datos,
    ),
    get(
        "/crm/datos/plantilla/*",
        Need::Any(&[(M::Datos, A::Importar)]),
        M::Mando,
    ),
    get(
        "/crm/datos/exportar",
        Need::Any(&[(M::Datos, A::Exportar)]),
        M::Datos,
    ),
    get(
        "/crm/datos/exportar/archivo",
        Need::Any(&[(M::Datos, A::Exportar)]),
        M::Datos,
    ),
    // Equipo y permisos. Cada página y cada operación afinan el permiso en `people`.
    get("/crm/ajustes/equipo", TEAM_ANY, M::Mando),
    get("/crm/ajustes/equipo/*", TEAM_ANY, M::Mando),
    get("/crm/ajustes/equipo/*/*", TEAM_ANY, M::Mando),
    get("/crm/ajustes/equipo/*/*/*", TEAM_ANY, M::Mando),
    post("/crm/ajustes/equipo", TEAM_ANY, M::Mando),
    post("/crm/ajustes/equipo/*", TEAM_ANY, M::Mando),
    post("/crm/ajustes/equipo/*/*", TEAM_ANY, M::Mando),
    post("/crm/ajustes/equipo/*/*/*", TEAM_ANY, M::Mando),
    // Salir de la vista previa es siempre posible.
    post("/crm/vista-previa", Need::Open, M::Mando),
];
fn matches(pattern: &str, path: &str) -> bool {
    let mut a = pattern.split('/');
    let mut b = path.split('/');
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(p), Some(s)) if p == "*" && !s.is_empty() => {}
            (Some(p), Some(s)) if p == s => {}
            _ => return false,
        }
    }
}
/// Permiso que exige una ruta y módulo que gobierna sus importes.
/// Gana la regla más concreta (más segmentos literales).
pub fn route(post: bool, path: &str) -> Option<(Need, M)> {
    let path = path.trim_end_matches('/');
    RULES
        .iter()
        .filter(|r| r.post == post && matches(r.path, path))
        .max_by_key(|r| r.path.split('/').filter(|s| *s != "*").count())
        .map(|r| (r.need, r.money))
}
impl Need {
    pub fn met(&self, g: &Grant) -> bool {
        match self {
            Need::Open => true,
            Need::Any(list) => list.iter().any(|(m, a)| g.can(*m, *a)),
            Need::All(list) => list.iter().all(|(m, a)| g.can(*m, *a)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogo_coherente() {
        for (i, info) in INFO.iter().enumerate() {
            assert_eq!(info.m as usize, i, "orden de {}", info.label);
            assert!(GROUPS.contains(&info.group));
            assert_eq!(info.acts[0].0, A::Ver, "{} empieza por Ver", info.label);
            assert!(M::parse(info.m.key()) == Some(info.m));
        }
        for t in &TEMPLATES {
            for (m, letters, _) in t.rows {
                for l in letters.chars() {
                    let a = ACTIONS.iter().find(|a| a.letter() == l).expect("letra");
                    assert!(m.has(*a), "{} · {} · {}", t.id, m.label(), a.label());
                }
            }
            let c = t.cells();
            assert_eq!(
                c,
                c.normalized(),
                "plantilla {} sin dependencias rotas",
                t.id
            );
            // En los roles de serie, quien ve importes ve los de todo lo que ve.
            for m in MODULES {
                assert!([NONE, c.get(*m, A::Ver)].contains(&c.get(*m, A::Importes)));
            }
        }
    }
    #[test]
    fn dependencias_solo_quitan_y_completar_solo_anade_lo_imprescindible() {
        let mut c = Cells::default();
        c.set(M::Presupuestos, A::Editar, ALL);
        assert_eq!(c.normalized(), Cells::default());
        let (full, added) = c.completed();
        assert!(added.contains(&(M::Presupuestos, A::Ver)));
        assert!(added.contains(&(M::Contactos, A::Ver)));
        assert_eq!(full.normalized(), full);
        // Editar un presupuesto exige ver sus importes: completar lo añade, nada más.
        assert!(added.contains(&(M::Presupuestos, A::Importes)));
        assert!(added.iter().all(|(_, a)| matches!(a, A::Ver | A::Importes)));
        let mut blind = full.clone();
        blind.set(M::Presupuestos, A::Importes, NONE);
        assert_eq!(blind.normalized().get(M::Presupuestos, A::Editar), NONE);
        assert_eq!(blind.normalized().get(M::Presupuestos, A::Ver), ALL);
        // Si los importes solo llegan a lo suyo, lo que los lleva tampoco va más lejos.
        for (m, a) in [
            (M::Presupuestos, A::Descargar),
            (M::Contratos, A::Descargar),
            (M::Contratos, A::Enviar),
            (M::Contratos, A::Editar),
        ] {
            blind.set(M::Contratos, A::Ver, ALL);
            blind.set(m, a, ALL);
        }
        for (own, other) in [(OWN, ALL), (NONE, ALL), (ALL, ALL)] {
            blind.set(M::Presupuestos, A::Importes, own);
            let c = blind.normalized();
            assert_eq!(c.get(M::Presupuestos, A::Ver), other);
            assert_eq!(c.get(M::Contratos, A::Editar), other);
            for (m, a) in [
                (M::Presupuestos, A::Editar),
                (M::Presupuestos, A::Descargar),
                (M::Contratos, A::Descargar),
                (M::Contratos, A::Enviar),
            ] {
                assert_eq!(c.get(m, a), own, "{} · {}", m.label(), a.label());
            }
        }
        // Una acción nunca alcanza más que «Ver».
        let mut c = Cells::default();
        c.set(M::Contactos, A::Ver, OWN);
        c.set(M::Contactos, A::Editar, ALL);
        assert_eq!(c.normalized().get(M::Contactos, A::Editar), OWN);
        // Una acción que no existe en el módulo no se puede conceder.
        c.set(M::Agenda, A::Eliminar, ALL);
        assert_eq!(c.get(M::Agenda, A::Eliminar), NONE);
    }
    #[test]
    fn lo_que_pierde_una_matriz_dice_que_lo_limita() {
        let mut c = Cells::default();
        for m in [M::Contactos, M::Presupuestos, M::Contratos] {
            c.set(m, A::Ver, ALL);
        }
        for a in [A::Descargar, A::Enviar, A::Editar] {
            c.set(M::Contratos, a, ALL);
        }
        // Sin importes en Presupuestos, el contrato no se saca; corregirlo, sí. Con los de lo suyo, solo lo suyo.
        let importes = (M::Presupuestos, A::Importes);
        for level in [NONE, OWN] {
            c.set(M::Presupuestos, A::Importes, level);
            let lost = [A::Enviar, A::Descargar].map(|a| (M::Contratos, a, level, importes));
            assert_eq!(c.trimmed(), lost);
        }
        c.set(M::Presupuestos, A::Importes, ALL);
        assert_eq!(c.trimmed(), []);
        // Lo que arrastra un módulo que falta se le achaca al que falta, no a los intermedios.
        c.set(M::Contactos, A::Ver, NONE);
        let lost = c.trimmed();
        assert!(lost.contains(&(M::Presupuestos, A::Ver, NONE, (M::Contactos, A::Ver))));
        assert!(lost.contains(&(M::Contratos, A::Ver, NONE, (M::Presupuestos, A::Ver))));
        // Una acción que llega más lejos que «Ver» se queda donde «Ver».
        c.set(M::Contactos, A::Ver, OWN);
        c.set(M::Contactos, A::Editar, ALL);
        assert!(
            c.trimmed()
                .contains(&(M::Contactos, A::Editar, OWN, (M::Contactos, A::Ver)))
        );
    }
    /// Toda ruta de la aplicación tiene que estar en la tabla de reglas: una ruta nueva
    /// sin regla quedaría denegada en producción, y esta prueba lo avisa antes.
    #[test]
    fn todas_las_rutas_tienen_regla() {
        let sources = [
            include_str!("server.rs"),
            include_str!("people.rs"),
            include_str!("import.rs"),
            include_str!("mail.rs"),
        ];
        let mut seen = 0;
        for src in sources {
            let mut rest = src;
            while let Some(i) = rest.find(".route(") {
                rest = &rest[i + 7..];
                let body = rest.trim_start();
                let Some(path) = body
                    .strip_prefix('"')
                    .and_then(|b| b.split_once('"'))
                    .map(|p| p.0)
                else {
                    continue;
                };
                // Rutas que no pasan por el guardián de sesión: llevan su propio secreto.
                if ["/crm/hooks/", "/crm/calendario/", "/crm/formulario/"]
                    .iter()
                    .any(|p| path.starts_with(p))
                {
                    continue;
                }
                // Los ajustes se autorizan área por área; una desconocida queda denegada.
                if path == "/ajustes/{area}" {
                    for area in ["empresa", "objetivo", "automatizaciones", "control"] {
                        let full = format!("/crm/ajustes/{area}");
                        assert!(route(false, &full).is_some(), "GET {full} no tiene regla");
                    }
                    assert!(route(true, "/crm/ajustes/empresa").is_some());
                    assert!(route(false, "/crm/ajustes/inventada").is_none());
                    assert!(route(true, "/crm/ajustes/inventada").is_none());
                    seen += 1;
                    continue;
                }
                let end = rest.find(".route(").unwrap_or(rest.len().min(600));
                let handlers = &rest[..end.min(rest.len())];
                let concrete: String = path
                    .split('/')
                    .map(|seg| if seg.starts_with('{') { "x1" } else { seg })
                    .collect::<Vec<_>>()
                    .join("/");
                let full = format!("/crm{}", if concrete == "/" { "" } else { &concrete });
                let reads = handlers.contains("get(");
                let writes = handlers.contains("post(");
                assert!(reads || writes, "ruta sin manejador reconocible: {path}");
                if reads {
                    assert!(route(false, &full).is_some(), "GET {full} no tiene regla");
                }
                if writes {
                    assert!(route(true, &full).is_some(), "POST {full} no tiene regla");
                }
                seen += 1;
            }
        }
        assert!(seen > 70, "se esperaban más rutas: {seen}");
    }
    #[test]
    fn alcance_por_registro() {
        let mut g = Grant {
            login: "ana".into(),
            ..Default::default()
        };
        g.team.insert("luis".into());
        g.dept.insert("eva".into());
        let none: [String; 0] = [];
        for (level, own, shared, team, dept, other) in [
            (NONE, false, false, false, false, false),
            (OWN, true, false, false, false, false),
            (SHARED, true, true, false, false, false),
            (TEAM, true, true, true, false, false),
            (DEPT, true, true, true, true, false),
            (ALL, true, true, true, true, true),
        ] {
            g.cells.0[M::Contactos as usize][A::Ver as usize] = level;
            let at = |p: &str, s: &[String]| g.reaches(M::Contactos, A::Ver, p, s);
            assert_eq!(at("ana", &none), own);
            assert_eq!(at("otro", &["ana".to_owned()]), shared);
            assert_eq!(at("luis", &none), team);
            assert_eq!(at("eva", &none), dept);
            assert_eq!(at("otro", &none), other);
            // Un registro sin responsable solo se ve con alcance total.
            assert_eq!(at("", &none), other);
        }
    }
    #[test]
    fn rutas_denegadas_por_defecto_y_regla_mas_concreta() {
        assert!(route(false, "/crm/inventada").is_none());
        assert!(route(true, "/crm/contactos").is_none());
        assert_eq!(route(false, "/crm").map(|r| r.0), Some(Need::Open));
        let (need, _) = route(false, "/crm/datos/lote/7/deshacer").expect("ruta");
        assert_eq!(need, Need::Any(&[(M::Datos, A::Restaurar)]));
        let (need, _) = route(false, "/crm/datos/lote/7/informe.csv").expect("ruta");
        assert_eq!(need, Need::Any(&[(M::Datos, A::Importar)]));
        let (need, _) = route(false, "/crm/ajustes/empresa").expect("ruta");
        assert_eq!(need, Need::Any(&[(M::Empresa, A::Ver)]));
        assert!(route(false, "/crm/ajustes/otra").is_none());
        assert!(route(false, "/crm/f/").is_none());
    }
    #[test]
    fn comercial_no_recibe_nada_de_administracion() {
        let c = Template::find(SALES).expect("plantilla").cells();
        for info in INFO
            .iter()
            .filter(|i| i.group == "Administración" && i.m != M::Datos)
        {
            assert!(ACTIONS.iter().all(|a| c.get(info.m, *a) == NONE));
        }
        for m in [M::Facturacion, M::Cobros, M::Mando, M::Buzon, M::Agentes] {
            assert_eq!(c.get(m, A::Ver), NONE);
        }
        assert!(Cells::full().covers(&c));
        assert!(!c.covers(&Cells::full()));
    }
}

#[cfg(test)]
mod review_scope_tests {
    use super::*;
    #[test]
    fn preview_intersects_teams_departments_and_private_shares() {
        for scope in [OWN, SHARED, TEAM, DEPT] {
            let mut observer = Grant {
                login: "uno".into(),
                ..Default::default()
            };
            observer.cells.set(M::Contactos, A::Ver, scope);
            observer.team.insert("norte".into());
            observer.dept.insert("ventas".into());
            let mut target = observer.clone();
            target.login = "dos".into();
            target.team = ["sur".to_string()].into();
            target.dept = ["soporte".to_string()].into();
            assert!(target.reaches(M::Contactos, A::Ver, "dos", &[]));
            target.observer = Some(Box::new(observer));
            for person in ["uno", "dos", "norte", "sur", "ventas", "soporte"] {
                assert!(!target.reaches(M::Contactos, A::Ver, person, &[]));
            }
            assert!(!target.reaches(M::Contactos, A::Ver, "otro", &["dos".into()]));
            assert_eq!(
                target.reaches(M::Contactos, A::Ver, "otro", &["uno".into(), "dos".into()]),
                scope != OWN
            );
        }
    }
    #[test]
    fn partial_permissions_never_unlock_company_summaries() {
        let mut g = Grant {
            cells: Cells::full(),
            ..Default::default()
        };
        assert!(g.company_reports());
        g.cells.set(M::Contactos, A::Ver, OWN);
        assert!(!g.company_reports());
        // Los agentes también reciben el objetivo del mes.
        g.cells = Cells::full();
        g.cells.set(M::Mando, A::Importes, NONE);
        assert!(!g.company_reports());
    }
}
