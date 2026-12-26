//! Lo que un cambio del directorio provoca en el resto del CRM: sesiones, conectores, móviles
//! y registros que cambian de manos. El directorio (`org`) decide qué hay que hacer y lo deja
//! en `Effects`; aquí se hace, justo después de guardarlo.
use super::*;

/// Aplica las consecuencias de un cambio fuera del directorio. Devuelve cuántos registros se
/// han reasignado, si se pidió alguna reasignación.
pub fn run(
    db: &Database,
    e: &org::Effects,
    g: &Grant,
    origin: Origin,
) -> Option<Result<usize, ()>> {
    if let Some(access) = auth::handle() {
        for login in &e.wipe {
            access.forget(login)
        }
        for login in &e.kill {
            access.kill(login, None);
            chat::forget(login)
        }
        for pair in &e.sessions {
            if let Some((login, id)) = pair.split_once('\n') {
                access.kill(login, Some(id))
            }
        }
        for login in &e.revoke {
            mcp::revoke_for(&access, login);
        }
    }
    for login in &e.revoke {
        iphone::forget(db, login)
    }
    let mut moved = None;
    for (from, to, kinds) in &e.reassign {
        match reassign(db, from, to, kinds) {
            Ok(n) => {
                if let Ok(total) = moved.get_or_insert(Ok(0)) {
                    *total += n
                }
                org::record(
                    db,
                    &g.login,
                    origin,
                    org::Draft::new(Action::RecordsMoved, org::name_of(from)).change(
                        "",
                        crate::import::wizard::plural(n, "registro", "registros"),
                    ),
                )
            }
            Err(_) => {
                moved = Some(Err(()));
                org::record(
                    db,
                    &g.login,
                    origin,
                    org::Draft::new(Action::RecordsMoved, org::name_of(from))
                        .result("error al guardar"),
                )
            }
        }
    }
    moved
}
