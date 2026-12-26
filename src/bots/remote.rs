//! Los agentes, vistos desde un conector: consultar su estado y pedir una ejecución. Con ellos sale el
//! Recepcionista, que es la revisión del correo: se consulta igual, pero se ejecuta solo.
use super::*;
use crate::mail::review;

fn iso(timestamp: i64) -> Option<String> {
    if timestamp == 0 {
        return None;
    }
    chrono::DateTime::from_timestamp(timestamp, 0).map(|d| d.to_rfc3339())
}

fn describe(b: &Bot, detail: bool) -> Value {
    let mut row = json!({"id":b.id.to_string(),"nombre":b.name,"funcion":b.job,"activo":b.active,"en_curso":b.busy,"proxima":iso(b.next),"ultima":iso(b.last),"estado":b.runs.first().map(|r|r.status),"modo":b.mode});
    if detail {
        row["historial"] = json!(
            b.runs
                .iter()
                .take(8)
                .map(|r| json!({"inicio":iso(r.time),"estado":r.status,"origen":r.source}))
                .collect::<Vec<_>>()
        );
    }
    row
}

/// La revisión del correo, contada como un agente más.
const RECEPTION: &str = "recepcionista";
fn reception(action: &str) -> Check<Value> {
    if action == "ejecutar_agente" {
        return Err("El Recepcionista revisa el correo solo. No se puede ejecutar desde aquí");
    }
    let on = crate::mail::ready() && review::on() > 0;
    let mut row = json!({"id":RECEPTION,"nombre":"Recepcionista","activo":on,"ejecucion_disponible":false,"programado":on});
    if !on {
        row["estado"] = json!("Apagado. Se activa en cada cuenta, en Ajustes → Correo");
        return Ok(row);
    }
    row["estado"] = json!(match review::trouble() {
        _ if crate::mail::rules::ai_stopped() =>
            "Parado: hay que volver a autorizar la IA en Ajustes → Correo".to_owned(),
        Some(why) => format!("La IA no contesta: {why}"),
        None => "En marcha".to_owned(),
    });
    let (counts, last) = review::tally(Utc::now().timestamp() - 86400);
    row["ultima"] = json!(iso(last));
    if action == "resultado_agente" {
        row["resultado"] = json!({"clasificaciones_ultimas_24h":counts});
    }
    Ok(row)
}

pub(crate) fn call(db: Db, hub: Arc<Hub>, action: &str, args: &Value) -> Check<Value> {
    let obj = args.as_object().ok_or("Se esperaba un objeto")?;
    if action == "listar_agentes" {
        if !obj.is_empty() {
            return Err("La lista no admite parámetros");
        }
        let mut rows = vec![reception(action)?];
        rows.extend(
            hub.items
                .lock()
                .map_err(|_| FAIL)?
                .iter()
                .map(|b| describe(b, false)),
        );
        return Ok(json!({"agentes":rows}));
    }
    if obj.len() != 1 {
        return Err("Indica únicamente el identificador de agente");
    }
    let id = args["id"]
        .as_str()
        .ok_or("Usa el id de texto de listar_agentes")?;
    if id == RECEPTION {
        return reception(action);
    }
    let number = id
        .parse::<u64>()
        .ok()
        .filter(|n| n.to_string() == id)
        .ok_or("Identificador de agente inválido")?;
    if action == "ejecutar_agente" {
        launch(hub, db, number, Source::Mcp, String::new(), None)?;
        return Ok(
            json!({"id":id,"estado":"Iniciado. Consulta estado_agente para comprobar el resultado."}),
        );
    }
    let items = hub.items.lock().map_err(|_| FAIL)?;
    let b = items
        .iter()
        .find(|b| b.id == number)
        .ok_or("Agente inexistente")?;
    let mut row = describe(b, action == "estado_agente");
    if action == "resultado_agente" {
        row["resultado"] = json!(
            b.runs
                .first()
                .filter(|r| r.status == Outcome::Done)
                .map(|r| &r.answer)
        );
        row["propuesta_para_revisar"] =
            json!(b.runs.first().is_some_and(|r| r.suggestion.is_some()));
    }
    Ok(row)
}
