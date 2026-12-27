//! Una pasada de sincronización sobre una cuenta: pide lotes al proveedor, guarda lo que
//! llega y solo entonces avanza el cursor. Un corte a medias repite el lote, no lo pierde.
use super::super::review;
use super::*;
use provider::Batch;
use store::Incoming;

/// Sincroniza una cuenta durante, como mucho, `budget` segundos. Si queda trabajo
/// (primera sincronización larga), lo deja anotado en el cursor y devuelve `more`.
/// `asked`: lo ha pedido una persona y está esperando.
pub async fn account(db: &Db, id: u64, budget: u64, asked: bool) -> Result<Report, Fail> {
    let Some(_lock) = Lock::take(id) else {
        return Err(Fail::new("busy"));
    };
    let Some(a) = store().account(id).filter(Account::active) else {
        return Err(Fail::new("account"));
    };
    // Sin nadie que pueda leerlo no se descarga nada.
    if !a.assigned() {
        return Err(Fail::new("unassigned"));
    }
    if a.sync.quota_until > now() {
        return Err(Fail::new("limit"));
    }
    let mut pass = Pass::new(db, a);
    match pass.run(budget, asked).await {
        Ok(()) => {
            succeeded(id, &pass.report, pass.gap);
            if pass.report.fresh > 0 {
                compose::reconcile(id);
            }
            Ok(pass.report)
        }
        Err(f) => {
            failed(id, &f);
            Err(f)
        }
    }
}
/// Lo que se prepara una sola vez para todos los lotes, y lo que se va contando.
struct Pass {
    /// La cuenta como quedó al guardar el último lote.
    a: Account,
    lot: u16,
    gap: u16,
    /// Un solo lote por pasada.
    single: bool,
    start: std::time::Instant,
    linker: Linker,
    set: rules::Set,
    /// Mensajes que ya están en el CRM sin Message-ID: se reconocen por otros datos.
    loose: Vec<store::Loose>,
    report: Report,
}
impl Pass {
    fn new(db: &Db, a: Account) -> Pass {
        let (lot, gap, single) = pace(&a);
        let start = std::time::Instant::now();
        let _ = store().edit_account(a.id, |a| a.sync.last_try = now());
        Pass {
            lot,
            gap,
            single,
            start,
            linker: Linker::new(db),
            set: rules::Set::load(),
            loose: if a.provider == Operator::Imap {
                store().loose(a.id).unwrap_or_default()
            } else {
                vec![]
            },
            report: Report::default(),
            a,
        }
    }
    /// Lote a lote, hasta terminar, agotar el tiempo o ceder el sitio a quien espera.
    async fn run(&mut self, budget: u64, asked: bool) -> Result<(), Fail> {
        let id = self.a.id;
        loop {
            let (bodies, finish) = self.wanted();
            let s = &self.a.sync;
            let mut batch =
                provider::sync(&self.a, &s.cursor, s.window, self.lot, bodies, finish).await?;
            self.unseat(&batch.renumbered).await;
            if batch.reset {
                // El proveedor empieza de nuevo (cursor caducado o buzón renumerado). No se
                // borra nada por ello: lo que vuelva a llegar se reconoce y se actualiza.
                eprintln!("correo: la cuenta {id} reinicia la lectura a petición del proveedor");
            }
            follow_moves(id, &batch);
            let messages = std::mem::take(&mut batch.messages);
            let fresh = self.take_in(messages).await?;
            for pid in &batch.gone {
                if store().forget(id, pid).unwrap_or(false) {
                    self.report.gone += 1
                }
            }
            self.report.fresh += fresh;
            self.report.more = batch.more;
            self.advance(&batch, fresh, finish)?;
            // La página ya está guardada. No volver a llamar a Gmail tras un 429 parcial.
            if let Some(retry) = batch.quota_retry {
                return Err(Fail {
                    retry,
                    ..Fail::new("limit")
                });
            }
            if self.single
                || !batch.more
                || self.a.sync.paused
                || self.start.elapsed().as_secs() >= budget
                || (!asked && WAITING.load(Ordering::Relaxed) > 0)
            {
                return Ok(());
            }
        }
    }
    /// Qué se pide en el siguiente lote: si trae los textos y si da por terminada la lectura.
    fn wanted(&self) -> (bool, bool) {
        let s = &self.a.sync;
        let first = !s.ready;
        // En la primera lectura de ventanas largas solo se traen metadatos; el contenido
        // se descarga cuando alguien abre el mensaje.
        let bodies = !first || (s.window != 0 && s.window <= 90);
        // Se pidió dejarlo aquí, o se llegó al tope: se da por terminada la primera
        // lectura y desde ahora solo entran los cambios. Lo descargado se queda.
        let finish = first && (s.cut || (s.cap > 0 && s.done >= s.cap as u64));
        (bodies, finish)
    }
    /// El servidor ha renumerado carpetas: los registros esperan a su mensaje.
    async fn unseat(&mut self, renumbered: &[String]) {
        let id = self.a.id;
        for prefix in renumbered {
            while store().unseat(id, prefix).unwrap_or(0) > 0 {
                tokio::task::yield_now().await;
            }
            self.loose = store().loose(id).unwrap_or_default();
        }
    }
    /// Guarda los mensajes del lote. Devuelve cuántos son nuevos; si uno falla, el lote
    /// entero se repetirá, porque el cursor no se ha movido.
    async fn take_in(&mut self, messages: Vec<Incoming>) -> Result<u32, Fail> {
        let id = self.a.id;
        let mut fresh = 0;
        // El enlace de una invitación es de quien la recibe: su copia no entra en el buzón de todos.
        let invites = if messages.iter().any(|m| m.folder == store::Role::Sent) {
            compose::letters(id)
        } else {
            vec![]
        };
        for (n, m) in messages.into_iter().enumerate() {
            // Todo el CRM comparte hilo: entre mensajes se atiende a quien esté esperando.
            if n % 3 == 2 {
                tokio::task::yield_now().await;
            }
            if m.pid.is_empty() || compose::copied(&invites, &m) {
                continue;
            }
            if m.meta && m.from.a.is_empty() && store().by_pid(id, &m.pid).ok().flatten().is_none()
            {
                // Cambio de estado de un mensaje que no tenemos (fuera de la ventana).
                continue;
            }
            // Era de un contacto que se ha borrado: del buzón no se ha ido, pero aquí no vuelve.
            let known = store().by_pid(id, &m.pid).ok().flatten().is_some();
            if !known && store().buried(&self.a.address, &m) {
                continue;
            }
            if self.a.provider != Operator::Gmail {
                relocate(&self.a, &m, &mut self.loose);
            }
            let seen = bounce::Arrival::of(&m);
            match take_as(&self.a, m, &self.linker, &self.set, true) {
                Ok(done) if done.fresh => {
                    fresh += 1;
                    bounce::arrived(done.id, &seen);
                    review::arrived(&self.a, done.id, &seen);
                }
                Ok(_) => self.report.changed += 1,
                Err(_) => return Err(Fail::new("partial")),
            }
        }
        Ok(fresh)
    }
    /// El cursor se guarda página a página: un reinicio continúa donde iba.
    fn advance(&mut self, batch: &Batch, fresh: u32, finish: bool) -> Result<(), Fail> {
        self.a = store()
            .edit_account(self.a.id, |a| {
                a.sync.cursor = batch.cursor.clone();
                a.sync.total += fresh as u64;
                if !a.sync.ready {
                    a.sync.done = batch.done.unwrap_or(a.sync.done + fresh as u64);
                    a.sync.target = batch.total.max(a.sync.done);
                    a.sync.exact = batch.exact;
                    a.sync.cut |= finish;
                }
                a.sync.ready = !batch.more;
                if a.sync.ready {
                    a.sync.resume = false;
                }
            })
            .map_err(|_| Fail::new("partial"))?;
        Ok(())
    }
}
/// Un mensaje movido desde otro programa llega como «desaparece el identificador
/// viejo y aparece uno nuevo». Si el Message-ID coincide con exactamente uno de
/// los nuevos, es el mismo mensaje: conserva su registro y todo lo del CRM.
fn follow_moves(id: u64, batch: &Batch) {
    for pid in &batch.gone {
        let Some(old) = store()
            .by_pid(id, pid)
            .ok()
            .flatten()
            .and_then(|i| store().msg(i).ok().flatten())
            .filter(|m| !m.mid.is_empty())
        else {
            continue;
        };
        let mut same = batch.messages.iter().filter(|m| {
            !m.meta
                && store::clean_id(&m.mid) == old.mid
                && store::clean_id(&m.pid) != old.pid
                && store().by_pid(id, &m.pid).ok().flatten().is_none()
        });
        if let (Some(new), None) = (same.next(), same.next()) {
            let _ = store().repid(old.id, &new.pid, &new.path);
        }
    }
}
/// Una pasada correcta borra los avisos y fija cuándo toca la siguiente.
fn succeeded(id: u64, report: &Report, gap: u16) {
    let at = now();
    let _ = store().edit_account(id, |a| {
        a.sync.last_ok = at;
        a.sync.quota_until = 0;
        a.sync.error.clear();
        a.sync.why.clear();
        a.sync.fails = 0;
        a.sync.fresh = report.fresh;
        a.sync.next = if report.more {
            at + gap as i64
        } else if a.sync.every > 0 {
            at + a.sync.every as i64 * 60
        } else {
            0
        };
        if matches!(a.state, AccountState::Reconnect | AccountState::Failing) {
            a.state = AccountState::Ok
        }
    });
}
fn failed(id: u64, f: &Fail) {
    let at = now();
    // El operario está con otras cuentas: no es un fallo de esta. Vuelve a la cola.
    if f.code == "busy" {
        let _ = store().edit_account(id, |a| a.sync.next = at + TURN);
        return;
    }
    // Un fallo del proveedor nunca borra ni marca nada: solo se anota y se reintenta.
    let _ = store().edit_account(id, |a| {
        a.sync.fails = a.sync.fails.saturating_add(1);
        a.sync.error = f.text().to_owned();
        a.sync.why = f.why.clone();
        a.sync.next = at + (f.retry as i64).max(backoff(a.sync.fails));
        a.sync.quota_until = if f.code == "limit" { a.sync.next } else { 0 };
        if f.code == "auth" && a.state != AccountState::Reconnect {
            a.sync.down = at
        }
        a.state = if f.code == "auth" {
            AccountState::Reconnect
        } else {
            AccountState::Failing
        };
    });
}
/// Protege contra identificadores reutilizados (un buzón IMAP puede renumerar sus UID; en
/// Gmail los identificadores no se reutilizan y esto no se aplica).
/// Si el identificador que llega ya es de otro mensaje (Message-ID distinto), el registro
/// antiguo se aparta en lugar de recibir los datos de un mensaje ajeno; y si el que llega es
/// un mensaje apartado antes, recupera su registro. Los que no tienen Message-ID se reconocen por
/// remitente, asunto y fecha.
fn relocate(a: &Account, m: &store::Incoming, loose: &mut Vec<store::Loose>) {
    // Un cambio de estado sin cabeceras no identifica el mensaje.
    if m.from.a.is_empty() {
        return;
    }
    let mid = store::clean_id(&m.mid);
    let known = store()
        .by_pid(a.id, &m.pid)
        .ok()
        .flatten()
        .and_then(|i| store().msg(i).ok().flatten());
    match known {
        Some(old) if !mid.is_empty() && !old.mid.is_empty() && old.mid != mid => {
            let _ = store().repid_as(old.id, &format!("{}{}", store::LOST, old.id), "", true);
        }
        Some(_) => return,
        None => {}
    }
    if !mid.is_empty() {
        let probe = store::Msg {
            account: a.id,
            mid,
            ..Default::default()
        };
        if let Some(lost) = store()
            .twin(&probe)
            .and_then(|i| store().msg(i).ok().flatten())
            .filter(|x| x.pid.starts_with(store::LOST))
        {
            let _ = store().repid_as(lost.id, &m.pid, &m.path, true);
            return;
        }
    }
    if let Some(i) = store::adopt(loose, m) {
        let one = loose.swap_remove(i);
        let _ = store().repid_as(one.id, &m.pid, &m.path, true);
    }
}
