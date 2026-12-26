//! El freno. Cada dirección de internet tiene un cupo que se rellena solo: a quien usa el CRM no se le nota,
//! y a quien prueba contraseñas le sobra tiempo para aburrirse.
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Zone {
    Pages,
    /// Entrar y aceptar una invitación.
    Entry,
    /// El conector y la firma.
    Remote,
}
impl Zone {
    /// Cuántas por segundo se recuperan y cuántas se pueden juntar.
    fn quota(self) -> (f64, f64) {
        match self {
            Zone::Pages => (20.0, 200.0),
            Zone::Entry => (0.5, 20.0),
            Zone::Remote => (5.0, 20.0),
        }
    }
}
/// Las que se recuerdan a la vez. Al llegar, se olvidan las que ya tienen el cupo entero.
const MANY: usize = 20_000;

#[derive(Default)]
pub(super) struct Limits {
    left: Mutex<HashMap<(IpAddr, Zone), (f64, Instant)>>,
    inside: Arc<Mutex<HashMap<Seat, usize>>>,
}
/// Desde dónde y si es por la puerta segura: quien llene la otra, que solo manda a esta, no la deja sin sitio.
type Seat = (IpAddr, bool);
/// Quien contrata una línea con IPv6 tiene millones de direcciones: cuenta la red, no cada una.
fn place(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => {
            let mut parts = v6.octets();
            parts[7..].fill(0);
            IpAddr::V6(parts.into())
        }
    }
}
impl Limits {
    pub fn pass(&self, ip: IpAddr, zone: Zone) -> bool {
        self.pass_at(ip, zone, Instant::now())
    }
    fn pass_at(&self, ip: IpAddr, zone: Zone, now: Instant) -> bool {
        let Ok(mut all) = self.left.lock() else {
            return true;
        };
        let full = |z: Zone, left: f64, at: Instant| {
            let (rate, top) = z.quota();
            (left + now.saturating_duration_since(at).as_secs_f64() * rate).min(top)
        };
        if all.len() >= MANY {
            all.retain(|(_, z), (left, at)| full(*z, *left, *at) < z.quota().1);
            // Siguen siendo muchas a la vez: antes frenar a todas que quedarse sin memoria.
            if all.len() >= MANY {
                return false;
            }
        }
        let slot = all
            .entry((place(ip), zone))
            .or_insert((zone.quota().1, now));
        let left = full(zone, slot.0, slot.1);
        *slot = ((left - 1.0).max(0.0), now);
        left >= 1.0
    }
    /// Entra una conexión, si no hay ya demasiadas desde el mismo sitio.
    pub fn enter(&self, ip: IpAddr, secure: bool, most: usize) -> Option<Inside> {
        let ip = (place(ip), secure);
        let mut all = self.inside.lock().ok()?;
        let n = all.entry(ip).or_default();
        if *n >= most {
            return None;
        }
        *n += 1;
        Some(Inside(self.inside.clone(), ip))
    }
}
/// Una conexión abierta. Al cerrarse deja el sitio.
pub(super) struct Inside(Arc<Mutex<HashMap<Seat, usize>>>, Seat);
impl Drop for Inside {
    fn drop(&mut self) {
        if let Ok(mut all) = self.0.lock()
            && let Some(n) = all.get_mut(&self.1)
        {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.1);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn insisting_gets_slower() {
        let (l, start) = (Limits::default(), Instant::now());
        let one: IpAddr = "203.0.113.7".parse().unwrap();
        let tries = |ip: IpAddr, z, at| (0..300).filter(|_| l.pass_at(ip, z, at)).count();
        assert_eq!(tries(one, Zone::Entry, start), 20);
        assert_eq!(tries(one, Zone::Entry, start + Duration::from_secs(10)), 5);
        // Ni otra persona ni el resto del CRM lo notan.
        assert_eq!(
            tries("203.0.113.8".parse().unwrap(), Zone::Entry, start),
            20
        );
        assert_eq!(tries(one, Zone::Pages, start), 200);
        let a: IpAddr = "2001:db8:1:2::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:77:ffff::9".parse().unwrap();
        assert_eq!(
            tries(a, Zone::Entry, start) + tries(b, Zone::Entry, start),
            20
        );
    }
    #[test]
    fn memory_has_a_ceiling() {
        let (l, start) = (Limits::default(), Instant::now());
        for n in 0..MANY as u32 + 10 {
            l.pass_at(IpAddr::V4(n.into()), Zone::Pages, start);
        }
        assert!(l.left.lock().unwrap().len() <= MANY);
        assert!(l.pass_at(
            "203.0.113.7".parse().unwrap(),
            Zone::Pages,
            start + Duration::from_secs(1)
        ));
        assert!(l.left.lock().unwrap().len() < 10);
    }
    #[test]
    fn a_crowd_from_one_place() {
        let l = Limits::default();
        let ip: IpAddr = "203.0.113.7".parse().unwrap();
        let held: Vec<_> = (0..5).filter_map(|_| l.enter(ip, true, 3)).collect();
        assert_eq!(held.len(), 3);
        drop(held);
        assert!(l.enter(ip, true, 3).is_some() && l.inside.lock().unwrap().is_empty());
    }
}
