//! Vocabulario de los archivos: qué palabras se aceptan para cada lista cerrada del CRM. Las
//! listas reciben la palabra ya plegada (`fold`): en minúsculas y sin acentos.
use super::*;

pub(super) fn stage_of(v: &str) -> Option<Stage> {
    Some(match v {
        "lead" | "prospecto" | "potencial" | "contacto" | "nuevo" | "nou" | "new" | "prospect"
        | "interesado" => Stage::Lead,
        "oportunidad" | "opportunity" | "negociacion" | "en negociacion" | "propuesta"
        | "presupuestado" | "oportunitat" | "cualificado" | "qualified" => Stage::Deal,
        "cliente" | "customer" | "client" | "activo" | "ganado" | "clienta" | "active" | "won" => {
            Stage::Client
        }
        "archivado" | "inactivo" | "baja" | "perdido" | "lost" | "descartado" | "ex cliente"
        | "excliente" | "arxivat" | "inactive" | "archived" => Stage::Archived,
        _ => return None,
    })
}
pub(super) fn deal_state(v: &str) -> Option<DealStatus> {
    Some(match v {
        "abierta" | "abierto" | "open" | "en curso" | "negociacion" | "en negociacion"
        | "pendiente" | "nueva" | "oberta" | "propuesta" | "in progress" => DealStatus::Open,
        "ganada" | "ganado" | "won" | "cerrada ganada" | "closed won" | "aceptada" | "vendido"
        | "guanyada" | "cerrada" => DealStatus::Won,
        "perdida" | "perdido" | "lost" | "closed lost" | "cerrada perdida" | "rechazada"
        | "descartada" | "cancelada" => DealStatus::Lost,
        _ => return None,
    })
}
pub(super) fn payment(v: &str) -> Option<PastState> {
    Some(match v {
        "cobrada" | "pagada" | "paid" | "liquidada" | "cobrado" | "pagado" | "si" | "cobrat"
        | "pagat" | "abonada" => PastState::Paid,
        "pendiente" | "impagada" | "unpaid" | "open" | "vencida" | "overdue" | "parcial"
        | "partial" | "no" | "pendent" | "emitida" | "enviada" | "pendiente de cobro"
        | "cobro parcial" => PastState::Pending,
        "anulada" | "cancelada" | "void" | "cancelled" | "canceled" | "anullada"
        | "rectificada" => PastState::Void,
        _ => return None,
    })
}
pub(super) fn priority(v: &str) -> Option<usize> {
    Some(match v {
        "normal" | "media" | "medium" | "mitjana" | "estandar" => 0,
        "baja" | "low" | "baixa" => 1,
        "alta" | "high" => 2,
        "urgente" | "urgent" | "critica" | "muy alta" | "critical" => 3,
        _ => return None,
    })
}
pub(super) fn phase(v: &str, columns: &[String]) -> Option<usize> {
    if let Some(i) = columns.iter().position(|c| fold(c) == v) {
        return Some(i);
    }
    Some(match v {
        "pendiente" | "por hacer" | "to do" | "todo" | "backlog" | "nuevo" | "no iniciado"
        | "planificado" => 0,
        "en curso" | "in progress" | "doing" | "activo" | "en marcha" | "en proceso"
        | "iniciado" => 1,
        "revision" | "review" | "en revision" | "pruebas" | "validacion" => 2,
        "hecho" | "terminado" | "done" | "completado" | "finalizado" | "cerrado" | "entregado"
        | "completed" => 3,
        _ => return None,
    })
}

/// Verdadero si la fila es un resto de plantilla o de exportación que no debe importarse.
pub(super) fn decoration(first: &str) -> Option<&'static str> {
    let f = fold(first);
    if f.starts_with("ejemplo") || f.starts_with("example") {
        Some("Es una fila de ejemplo de la plantilla y no se importa.")
    } else if matches!(
        f.as_str(),
        "total" | "totales" | "suma" | "subtotal" | "totals" | "sum"
    ) {
        Some("Es una fila de totales y no se importa.")
    } else {
        None
    }
}
