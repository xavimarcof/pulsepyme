//! Sincronización con los proveedores: incremental, con cursores persistentes, un solo
//! proceso por cuenta, reintentos con espera progresiva y sin borrados por omisión.
//!
//! La sincronización automática parte siempre de una decisión expresa: de una persona en esa
//! cuenta, o de quien pidió terminar la primera descarga. Lo decide `allowed`. La bandeja de salida
//! y la cola de cambios pendientes funcionan siempre: solo mueven lo que una persona ha ordenado.
use super::provider::{self, Change, Fail};
use super::store::{self, Account, AccountState, Operator, Pending, Role};
use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

mod pages;
mod pass;
pub use pages::{counted, manual, percent, status, thousands, unwatched};
pub use pass::account;

static BUSY: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// Reserva la cuenta mientras dura una sincronización. Se libera al soltarla.
struct Lock(u64);
impl Lock {
    fn take(id: u64) -> Option<Lock> {
        let mut b = BUSY.lock().ok()?;
        if b.contains(&id) {
            return None;
        }
        b.push(id);
        Some(Lock(id))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        if let Ok(mut b) = BUSY.lock() {
            b.retain(|x| *x != self.0)
        }
    }
}
pub fn busy(id: u64) -> bool {
    BUSY.lock().is_ok_and(|b| b.contains(&id))
}
/// ¿Puede avanzar esta cuenta sin que nadie pulse nada? Hay dos vías, las dos expresas: la persona lo
/// ha elegido en la cuenta (`auto`), o ha pedido continuar en segundo plano la primera lectura
/// (`resume`).
fn allowed(a: &Account) -> bool {
    let partial = !a.sync.ready && (!a.sync.cursor.is_empty() || a.sync.quota_until > 0);
    a.active()
        && a.assigned()
        && !a.sync.paused
        && a.state != AccountState::Reconnect
        && ((a.sync.auto && (a.sync.every > 0 || partial)) || (!a.sync.ready && a.sync.resume))
}
/// Ritmo de la descarga: mensajes por lote, segundos entre lotes y si cada pasada hace un
/// solo lote. Gmail en segundo plano va despacio a propósito: su cuota es por minuto.
fn pace(a: &Account) -> (u16, u16, bool) {
    let slow = a.provider == Operator::Gmail && (a.sync.resume || a.sync.auto);
    let lot = match a.sync.lot {
        0 if slow => 15,
        0 => 50,
        n => n.clamp(5, 100),
    };
    let gap = match a.sync.gap {
        0 if slow => 30,
        0 => 5,
        n => n.min(600),
    };
    (lot, gap, slow || a.sync.gap > 0)
}
fn due(a: &Account, at: i64) -> bool {
    a.sync.next.max(a.sync.quota_until) <= at && allowed(a)
}
/// Lo que viene marcado al conectar un buzón o al configurar uno nuevo.
pub const USUAL: u16 = 15;
pub const INTERVALS: [(u16, &str); 5] = [
    (0, "Manual"),
    (5, "Cada 5 minutos"),
    (15, "Cada 15 minutos"),
    (30, "Cada 30 minutos"),
    (60, "Cada hora"),
];
pub const WINDOWS: [(u16, &str); 5] = [
    (7, "Últimos 7 días"),
    (30, "Últimos 30 días"),
    (90, "Últimos 90 días"),
    (365, "Último año"),
    (0, "Todo el buzón"),
];
/// Espera tras `fails` errores seguidos: 1, 2, 4, 8, 16, 30 y 60 minutos.
pub fn backoff(fails: u8) -> i64 {
    match fails {
        0 | 1 => 60,
        2 => 120,
        3 => 240,
        4 => 480,
        5 => 960,
        6 => 1800,
        _ => 3600,
    }
}
#[derive(Default)]
pub struct Report {
    pub fresh: u32,
    pub changed: u32,
    pub gone: u32,
    pub more: bool,
}
/// Personas esperando a que su «Sincronizar ahora» tenga sitio: el trabajo de fondo cede la
/// plaza al terminar el lote que tiene entre manos.
static WAITING: AtomicUsize = AtomicUsize::new(0);
/// Lo que se espera cuando el operario está atendiendo a otras cuentas.
const TURN: i64 = 10;
/// Aplica en el proveedor los cambios pendientes (leído, destacado, mover). Los que el
/// proveedor no admite quedan como cambios locales, visibles como tales.
///
/// Cada cambio ocupa siempre el mismo sitio en la cola, falle las veces que falle. Si una
/// cuenta no responde, sus demás cambios esperan con el primero: no se insiste con cada uno.
pub async fn flush(limit: usize) {
    let Ok(mut ops) = store().ops() else { return };
    let at = now();
    let stale = superseded(&ops);
    if !stale.is_empty() && store().drop_ops(&stale).is_ok() {
        ops.retain(|o| !stale.contains(&o.id));
    }
    // Uno que falla una y otra vez puede ser cosa suya: a partir del tercer intento ya no
    // retiene a los demás.
    let mut held: HashSet<u64> = ops
        .iter()
        .filter(|o| o.after > at && !o.error.is_empty() && o.tries <= 3)
        .map(|o| o.account)
        .collect();
    let mut n = 0;
    for op in ops.into_iter().filter(|o| o.after <= at) {
        if n >= limit {
            break;
        }
        if held.contains(&op.account) {
            continue;
        }
        let Some(a) = store().account(op.account).filter(Account::active) else {
            let _ = store().settle_op(&op, true);
            continue;
        };
        // Sin acceso, o dentro de una espera que ha pedido el proveedor: aguardan enteros.
        if a.state == AccountState::Reconnect || a.sync.quota_until > at {
            held.insert(a.id);
            continue;
        }
        n += 1;
        let Ok(Some(m)) = store().msg(op.msg) else {
            let _ = store().settle_op(&op, true);
            continue;
        };
        let Some((change, hold)) = change_of(op.what, op.target) else {
            let _ = store().settle_op(&op, true);
            continue;
        };
        match provider::modify(&a, &[&m], &change).await {
            Ok(moved) => {
                for (old, new, path) in moved {
                    if old == m.pid {
                        let _ = store().repid(m.id, &new, &path);
                    }
                }
                // El proveedor ya refleja el cambio: la próxima sincronización lo confirmará.
                let _ = store().edit(m.id, |m| m.hold &= !hold);
                let _ = store().settle_op(&op, true);
            }
            Err(f)
                if matches!(
                    f.code.as_str(),
                    "scope" | "unsupported" | "gone" | "invalid" | "account"
                ) =>
            {
                // No se puede aplicar: el cambio se queda en el CRM.
                let _ = store().settle_op(&op, true);
            }
            Err(f) => {
                held.insert(a.id);
                let mut again = op;
                again.error = f.code.clone();
                if f.code == "busy" {
                    // Esperar turno no gasta ninguno de los intentos.
                    again.after = at + TURN;
                } else {
                    again.tries = again.tries.saturating_add(1);
                    again.after = at + (f.retry as i64).max(backoff(again.tries));
                }
                let _ = store().settle_op(&again, again.tries >= 8);
            }
        }
    }
}
/// Lo que hay que pedir al proveedor, y la marca que protege ese cambio en el CRM hasta que
/// el proveedor lo refleje. Nada si esta versión no conoce el cambio.
pub fn change_of(what: Pending, folder: u8) -> Option<(Change, u8)> {
    let mut c = Change::default();
    let hold = match what {
        Pending::Read | Pending::Unread => {
            c.unread = Some(what == Pending::Unread);
            store::HOLD_READ
        }
        Pending::Star | Pending::Unstar => {
            c.starred = Some(what == Pending::Star);
            store::HOLD_STAR
        }
        Pending::Move => {
            c.to = Some(Role::destination(folder));
            store::HOLD_FOLDER
        }
        Pending::Other(_) => return None,
    };
    Some((c, hold))
}
/// Cambios que otro posterior del mismo mensaje deja sin efecto (leído y después no leído,
/// archivado y después a la papelera): solo se aplica el último de cada clase.
fn superseded(ops: &[store::Op]) -> Vec<u64> {
    let class = |what: Pending| match what {
        Pending::Read | Pending::Unread => 0u8,
        Pending::Star | Pending::Unstar => 1,
        Pending::Move => 2,
        Pending::Other(_) => 3,
    };
    let mut last: HashMap<(u64, u8), u64> = HashMap::new();
    for o in ops {
        let slot = last.entry((o.msg, class(o.what))).or_default();
        *slot = (*slot).max(o.id);
    }
    ops.iter()
        .filter(|o| last.get(&(o.msg, class(o.what))) != Some(&o.id))
        .map(|o| o.id)
        .collect()
}
/// Como mucho dos cuentas descargando a la vez: mandan la memoria y las cuotas.
static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// Sincronización de fondo de las cuentas que lo tienen permitido. Va en su propia tarea:
/// por muchos buzones que haya, la bandeja de salida no espera a que terminen.
async fn rounds(db: Db) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        if disk::tight() {
            continue;
        }
        let at = now();
        let mut list: Vec<(i64, u64)> = store()
            .accounts()
            .iter()
            .filter(|a| due(a, at) && provider::available(a.provider))
            .map(|a| (a.sync.next, a.id))
            .collect();
        // Primero la que lleva más tiempo esperando.
        list.sort();
        for (_, id) in list {
            let Ok(slot) = SLOTS.acquire().await else {
                return;
            };
            // Puede haber cambiado mientras esperaba su turno (pausada, retirada…).
            if !store().account(id).is_some_and(|a| due(&a, now())) {
                continue;
            }
            let db = db.clone();
            tokio::spawn(async move {
                let _slot = slot;
                let _ = account(&db, id, 20, false).await;
                files::prefetch(id).await;
            });
        }
    }
}
/// Bucle de fondo: bandeja de salida y cambios pendientes. La sincronización y la retirada
/// de cuentas van aparte.
pub async fn run(db: Db) {
    tokio::spawn(rounds(db.clone()));
    tokio::spawn(retire::resume(db.clone()));
    tokio::spawn(bounce::run(db.clone()));
    tokio::spawn(review::run(db.clone()));
    let mut tick: u64 = 0;
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        // Sin sitio no se envía: no se podría apuntar que ya ha salido, y saldría dos veces.
        if disk::tight() {
            continue;
        }
        tick += 1;
        // Qué cuentas ofrecen los operarios: al arrancar y cada cinco minutos. Solo pide
        // la lista de cuentas; no descarga correo.
        if tick % 150 == 1 {
            setup::discover().await;
        }
        compose::tick(&db).await;
        if tick % 3 == 0 {
            flush(20).await;
        }
        if tick % 1800 == 0 {
            files::sweep();
        }
    }
}
/// Cuentas que la persona puede poner a sincronizar: las que consulta y, si lleva el correo, las
/// compartidas. `one`: solo esa; 0, todas.
fn targets(me: &Me, one: u64) -> Vec<u64> {
    let manage = team::can(M::CorreoCuentas, A::Configurar) || team::can(M::Buzon, A::Configurar);
    store()
        .accounts()
        .into_iter()
        .filter(|a| a.active() && (one == 0 || a.id == one))
        .filter(|a| me.account(a.id).is_some() || (manage && !a.personal))
        .map(|a| a.id)
        .collect()
}
/// Lo que ha dado de sí un «Sincronizar ahora».
struct Asked {
    fresh: u32,
    /// Queda correo por traer, o alguna cuenta sigue en segundo plano.
    more: bool,
    /// El último fallo; vacío si no ha habido.
    error: &'static str,
}
/// Sincroniza estas cuentas porque lo pide una persona, que está esperando.
async fn attend(db: &Db, targets: Vec<u64>) -> Asked {
    let mut fresh = 0;
    let mut more = false;
    let mut error = "";
    // Una sola cuenta se espera hasta el final de su tramo. Con varias, lo que no haya
    // terminado a los 25 segundos sigue en segundo plano: la página no se queda colgada.
    let until = tokio::time::Instant::now()
        + std::time::Duration::from_secs(if targets.len() == 1 { 90 } else { 25 });
    let jobs: Vec<_> = targets
        .into_iter()
        .map(|id| {
            let db = db.clone();
            tokio::spawn(async move {
                WAITING.fetch_add(1, Ordering::Relaxed);
                let _slot = SLOTS.acquire().await;
                WAITING.fetch_sub(1, Ordering::Relaxed);
                account(&db, id, 20, true).await
            })
        })
        .collect();
    for job in jobs {
        match tokio::time::timeout_at(until, job).await {
            Ok(Ok(Ok(r))) => {
                fresh += r.fresh;
                more |= r.more;
            }
            // Ya se estaba sincronizando, o el operario tiene cola: sigue en segundo plano.
            Ok(Ok(Err(e))) if e.code == "busy" => more = true,
            Ok(Ok(Err(e))) => error = e.text(),
            Ok(Err(_)) => error = provider::explain("network"),
            Err(_) => more = true,
        }
    }
    if fresh > 0 {
        // Quien ha sincronizado para saber si algo ha rebotado lo ve en la página que vuelve.
        bounce::caught_up().await
    }
    Asked { fresh, more, error }
}
/// La frecuencia que se enseña marcada: la que tiene la cuenta o, si todavía nadie ha decidido cómo se usa, la
/// habitual. Proponerla no la activa: eso lo hace quien guarda.
pub fn proposed(a: Option<&Account>) -> u16 {
    match a {
        Some(a) if a.active() && a.assigned() => a.sync.every,
        _ => USUAL,
    }
}
/// ¿Continuará sola?
pub fn automatic(a: &Account) -> bool {
    allowed(a)
}
/// ¿Entra su correo solo cuando alguien lo pide?
pub fn by_hand(a: &Account) -> bool {
    let alone = a.sync.auto && a.sync.every > 0 && !a.sync.paused;
    a.active() && a.state != AccountState::Reconnect && !alone
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_saved_interval_does_nothing_without_express_consent() {
        let mut a = Account {
            id: 7,
            provider: Operator::Imap,
            everyone: true,
            ..Default::default()
        };
        a.sync.every = 15;
        a.sync.ready = true;
        assert!(!due(&a, 100));
        a.sync.auto = true;
        assert!(due(&a, 100));
        a.sync.paused = true;
        assert!(!due(&a, 100));
        // Primera lectura en segundo plano: solo hasta que termina.
        a.sync = store::Sync {
            resume: true,
            ..Default::default()
        };
        assert!(due(&a, 100));
        a.sync.ready = true;
        assert!(!due(&a, 100));
        a.state = AccountState::Wiping;
        a.sync.auto = true;
        a.sync.every = 5;
        assert!(!due(&a, 100));
    }
    #[test]
    fn un_buzon_nuevo_propone_la_frecuencia_habitual_y_uno_en_uso_la_suya() {
        assert!(INTERVALS.iter().any(|(m, _)| *m == USUAL));
        assert_eq!(proposed(None), USUAL);
        let mut a = Account::default();
        assert_eq!(proposed(Some(&a)), USUAL);
        a.everyone = true;
        assert_eq!(proposed(Some(&a)), 0, "en manual se queda en manual");
        a.sync.every = 60;
        assert_eq!(proposed(Some(&a)), 60);
        a.state = AccountState::Off;
        assert_eq!(proposed(Some(&a)), USUAL);
    }
    #[test]
    fn gmail_en_automatico_va_despacio() {
        let mut a = Account {
            provider: Operator::Gmail,
            everyone: true,
            ..Default::default()
        };
        (a.sync.every, a.sync.auto) = (15, true);
        assert_eq!(pace(&a), (15, 30, true));
        a.provider = Operator::Imap;
        assert_eq!(pace(&a), (50, 5, false));
    }
    #[test]
    fn a_mano_es_solo_lo_que_nadie_lee_por_su_cuenta() {
        let mut a = Account {
            provider: Operator::Imap,
            everyone: true,
            ..Default::default()
        };
        assert!(by_hand(&a));
        a.sync.every = 15;
        assert!(by_hand(&a), "una frecuencia sin activar no trae nada");
        a.sync.auto = true;
        assert!(!by_hand(&a));
        a.sync.paused = true;
        assert!(by_hand(&a));
        a.state = AccountState::Reconnect;
        assert!(!by_hand(&a), "eso ya se dice de otra manera");
    }
    #[test]
    fn only_the_last_change_of_each_kind_counts() {
        let op = |id, msg, what| store::Op {
            id,
            msg,
            what,
            ..Default::default()
        };
        let ops = [
            op(1, 7, Pending::Read),
            op(2, 7, Pending::Move),
            op(3, 7, Pending::Unread),
            op(4, 8, Pending::Read),
            op(5, 7, Pending::Star),
            op(6, 7, Pending::Move),
        ];
        assert_eq!(superseded(&ops), [1, 2]);
        assert!(superseded(&ops[3..5]).is_empty());
    }
    #[test]
    fn quota_persists_and_respects_pause_and_disconnect() {
        let mut a = Account {
            id: 2,
            provider: Operator::Gmail,
            everyone: true,
            ..Default::default()
        };
        a.sync.auto = true;
        a.sync.quota_until = 500;
        a.sync.next = 300;
        let mut a: Account = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert!(!due(&a, 499));
        assert!(due(&a, 500));
        a.sync.paused = true;
        assert!(!due(&a, 501));
        a.sync.paused = false;
        for state in [AccountState::Off, AccountState::Reconnect] {
            a.state = state;
            assert!(!due(&a, 501));
        }
        a.state = AccountState::Ok;
        a.everyone = false;
        assert!(!due(&a, 501));
    }
}
