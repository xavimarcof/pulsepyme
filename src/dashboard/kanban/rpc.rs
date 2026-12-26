//! Proyectos para los agentes y conectores.
use super::{
    ops::{Edit, ProjectOp, apply},
    *,
};
use serde_json::{Value, json};

// Separate scopes. Never expose costs, comments, links or contact details in this projection.
pub fn rpc(db: &Database, name: &str, args: Value) -> Res<Value> {
    if !team::agent() {
        return Err("Acceso denegado".into());
    }
    if name == "listar_proyectos" {
        let s = read(db)?;
        let cs = pool(db)?;
        let empty = Project::default();
        let all = items(&s, &cs, &empty);
        let offset = args
            .get("inicio")
            .and_then(Value::as_u64)
            .unwrap_or_default() as usize;
        let rows:Vec<_>=all.iter().filter(|r|!r.p.archived).skip(offset).take(30).map(|r|json!({
 "id":r.key,"titulo":r.title,"revision":r.p.log.len(),"columna":r.p.phase,"prioridad":PRIORITY[r.p.priority],"entrega":r.p.due,"tareas":r.p.tasks.iter().take(40).enumerate().map(|(i,(t,b))|json!({"id":i,"texto":t,"hecha":b,"padre":r.p.parent.get(&i)})).collect::<Vec<_>>(),"total_tareas":r.p.tasks.len()
 })).collect();
        return Ok(
            json!({"columnas":columns(&s),"proyectos":rows,"total":all.iter().filter(|r|!r.p.archived).count()}),
        );
    }
    let mut f = Edit {
        key: args["id"].as_str().ok_or("Falta proyecto")?.into(),
        rev: args["revision"].as_u64().ok_or("Falta revisión")? as usize,
        ..Default::default()
    };
    match name {
        "mover_proyecto" => {
            f.op = ProjectOp::Move;
            f.phase = args["columna"].as_u64().ok_or("Falta columna")? as usize
        }
        "agregar_tarea_proyecto" => {
            f.op = ProjectOp::Task;
            f.task = args["texto"].as_str().ok_or("Falta tarea")?.into()
        }
        _ => return Err("Operación denegada".into()),
    }
    apply(db, f)
        .map_err(|_| "Actualiza el tablero y comprueba la revisión y las tareas abiertas")?;
    Ok(json!({"guardado":true}))
}
