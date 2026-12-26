//! Cambios en los ajustes del correo. Una función por operación, y cada una comprueba lo
//! primero si la persona puede hacerla.
use super::*;

choices! {
    /// Cambios que se piden en los ajustes del correo.
    pub(super) enum SetupOp {
        Company = "empresa",
        Signature = "firma",
        Account = "cuenta",
        /// Volver a leer el buzón desde el principio.
        Restart = "reiniciar",
        Pause = "pausar",
        Resume = "continuar",
        /// Dar por terminada la primera descarga.
        Finish = "cancelar",
    }
}
/// Por qué no se ha hecho.
pub(super) enum Halt {
    Refused(Refusal),
    /// Hay que corregir algo: se explica con estas palabras.
    Again(String),
}
impl From<Refusal> for Halt {
    fn from(why: Refusal) -> Halt {
        Halt::Refused(why)
    }
}
/// Lo que se ha hecho, contado a la persona.
type Answer = Result<&'static str, Halt>;

fn again(text: &str) -> Halt {
    Halt::Again(text.into())
}
/// Comprueba quién lo pide y hace un cambio.
pub(super) fn change(db: &Database, f: &org::Fields) -> Answer {
    if team::preview() {
        return Err(Refusal::Forbidden.into());
    }
    // Una cuenta que se está eliminando no admite ningún cambio.
    if f.id("id") != 0
        && store()
            .account(f.id("id"))
            .is_some_and(|a| a.state == AccountState::Wiping)
    {
        return Err(again(
            "Esa cuenta se está eliminando del CRM: ya no admite cambios",
        ));
    }
    match SetupOp::parse(f.get("op")) {
        SetupOp::Company => company(db, f),
        SetupOp::Signature => signature(db, f),
        SetupOp::Account => account(db, f),
        SetupOp::Restart => restart(db, f),
        op @ (SetupOp::Pause | SetupOp::Resume | SetupOp::Finish) => download(db, f, op),
        SetupOp::Unknown => Err(Refusal::Invalid.into()),
    }
}
fn log(db: &Database, action: org::Action, target: String, before: String, after: String) {
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(action, target).change(before, after),
    )
}
fn num(f: &org::Fields, k: &str, lo: u64, hi: u64, def: u64) -> u64 {
    f.get(k).parse::<u64>().map_or(def, |v| v.clamp(lo, hi))
}
fn company(db: &Database, f: &org::Fields) -> Answer {
    if !manage() {
        return Err(Refusal::Forbidden.into());
    }
    let mut s = settings();
    let before = format!("IA {} · Gmail a la IA {}", s.ai, s.ai_gmail);
    s.undo = num(f, "undo", 0, 30, 10) as u8;
    s.max_send_mb = num(f, "max_send", 1, 25, 15) as u16;
    s.max_att_mb = num(f, "max_att", 1, 25, 20) as u16;
    s.cache_mb = num(f, "cache", 50, 20000, 512) as u32;
    s.signature = clean::compose_html(&clean::typed_html(f.get("firma")));
    s.ai = f.get("ai") == "1";
    s.ai_gmail = s.ai && f.get("ai_gmail") == "1";
    // La autorización vale para los proveedores que se están viendo, no para otros futuros ni para los
    // que alguien haya puesto mientras tanto.
    s.ai_for = ia::mail_providers();
    if s.ai && f.has("ai_para") && f.get("ai_para") != s.ai_for {
        return Err(again(
            "Los proveedores de IA han cambiado mientras tenías esta página abierta: revísalos y vuelve a guardar",
        ));
    }
    s.default_account = f.id("predeterminada");
    save_settings(&s).map_err(|_| Refusal::Broken)?;
    log(
        db,
        org::Action::MailSettings,
        "Correo de la empresa".into(),
        before,
        format!("IA {} · Gmail a la IA {}", s.ai, s.ai_gmail),
    );
    Ok("Ajustes guardados")
}
fn signature(db: &Database, f: &org::Fields) -> Answer {
    if !sign() {
        return Err(Refusal::Forbidden.into());
    }
    let a = store().account(f.id("id")).ok_or(Refusal::Missing)?;
    let html = clean::compose_html(&clean::typed_html(f.get("firma")));
    store()
        .edit_account(a.id, |a| a.signature = html)
        .map_err(|_| Refusal::Broken)?;
    log(
        db,
        org::Action::MailSignature,
        a.address.clone(),
        String::new(),
        "Firma de la cuenta actualizada".into(),
    );
    Ok("Firma guardada")
}
/// Cambios pedidos en una cuenta, ya comprobados.
struct Edit {
    /// El buzón compartido pasa a ser personal de `owner`.
    convert: bool,
    owner: String,
    every: u16,
    window: u16,
    users: Vec<String>,
    groups: Vec<u64>,
    aliases: Vec<String>,
}
impl Edit {
    /// Lee el formulario, o dice por qué no vale.
    fn read(f: &org::Fields, a: &Account) -> Result<Edit, Halt> {
        let live = org::live();
        let kind = f.get("tipo");
        let owner = f.get("titular").to_owned();
        let convert =
            kind == "personal" && !a.personal && (fresh(a) || f.get("personal_ok") == "1");
        if kind == "personal" && !a.personal && !convert {
            return Err(again(
                "Para convertir el buzón en personal marca la casilla de confirmación",
            ));
        }
        if convert && !is_active(&live, &owner) {
            return Err(again("Elige quién es el titular del buzón personal"));
        }
        let every = num(f, "cada", 0, 1440, 0) as u16;
        if every != 0 && !sync::INTERVALS.iter().any(|(m, _)| *m == every) {
            return Err(Refusal::Invalid.into());
        }
        let window = num(f, "ventana", 0, 365, 30) as u16;
        if !a.sync.ready && f.has("ventana") {
            if !sync::WINDOWS.iter().any(|(d, _)| *d == window) {
                return Err(Refusal::Invalid.into());
            }
            if window == 0 && f.get("todo_ok") != "1" {
                return Err(again(
                    "Para traer todo el historial marca la casilla de confirmación",
                ));
            }
        }
        Ok(Edit {
            convert,
            owner,
            every,
            window,
            users: chosen_people(f, &live),
            groups: chosen_groups(f, &live),
            aliases: connect::aliases(f.get("alias"), &a.address).map_err(Halt::Again)?,
        })
    }
    /// Solo cambia lo que el formulario trae: hay campos que no salen en todas las cuentas.
    fn apply(self, f: &org::Fields, a: &mut Account) {
        a.name = connect::visible_name(f.get("nombre"));
        if f.has("color") {
            a.color = if f.get("color_propio") == "1" {
                connect::color(f.get("color"))
            } else {
                String::new()
            };
        }
        if f.has("alias") && a.provider == Operator::Imap {
            a.aliases = self.aliases;
        }
        if f.has("archivos") {
            a.files = Download::parse(f.get("archivos")).unwrap_or_default();
        }
        if f.has("lote") {
            a.sync.lot = match num(f, "lote", 0, 100, 0) as u16 {
                0 => 0,
                n => n.max(5),
            };
            a.sync.gap = num(f, "espera", 0, 600, 0) as u16;
            a.sync.cap = num(f, "tope", 0, 500_000, 0) as u32;
        }
        if f.has("carpetas") {
            a.folders = connect::folders(f, &a.known);
        }
        if self.convert {
            a.personal = true;
            a.owner = self.owner;
            a.everyone = false;
            a.users.clear();
            a.groups.clear();
        } else if !a.personal {
            // Un buzón personal no cambia de manos desde esta pantalla.
            a.everyone = f.get("todos") == "1";
            a.users = if a.everyone { vec![] } else { self.users };
            a.groups = if a.everyone { vec![] } else { self.groups };
        }
        // Guardar una frecuencia en esta pantalla es pedir que se sincronice sola.
        a.sync.every = self.every;
        a.sync.auto = self.every > 0;
        a.sync.paused = f.get("pausa") == "1";
        if !a.sync.ready && f.has("ventana") {
            a.sync.window = self.window;
        }
        if self.every > 0 && a.sync.next == 0 {
            a.sync.next = now()
        }
        a.ai = f.get("ai") == "1";
        // Lo que ya había llegado no se revisa: cuenta desde que se activa.
        a.review = match a.ai && !a.personal && f.get("revisar") == "1" {
            true if a.review != 0 => a.review,
            true => now(),
            false => 0,
        };
    }
}
/// Lo que se apunta de una cuenta al cambiarla.
fn told(a: &Account) -> String {
    let yes = |on: bool| if on { "sí" } else { "no" };
    format!(
        "{} · cada {} min · IA {} · revisión {}",
        access(a),
        a.sync.every,
        yes(a.ai),
        yes(a.review != 0)
    )
}
fn account(db: &Database, f: &org::Fields) -> Answer {
    if !manage() {
        return Err(Refusal::Forbidden.into());
    }
    let a = store().account(f.id("id")).ok_or(Refusal::Missing)?;
    let edit = Edit::read(f, &a)?;
    let before = told(&a);
    let done = store()
        .edit_account(a.id, |a| edit.apply(f, a))
        .map_err(|_| Refusal::Broken)?;
    log(
        db,
        org::Action::MailAccount,
        done.address.clone(),
        before,
        told(&done),
    );
    Ok("Cuenta guardada")
}
/// Volver a leer el buzón desde el principio.
fn restart(db: &Database, f: &org::Fields) -> Answer {
    if !manage() {
        return Err(Refusal::Forbidden.into());
    }
    let a = store()
        .account(f.id("id"))
        .filter(Account::active)
        .ok_or(Refusal::Missing)?;
    store()
        .edit_account(a.id, |a| {
            a.sync.cursor.clear();
            a.sync.ready = false;
            a.sync.error.clear();
            a.sync.fails = 0;
            a.sync.next = now();
            (a.sync.done, a.sync.target, a.sync.exact) = (0, 0, false);
            a.sync.cut = false;
        })
        .map_err(|_| Refusal::Broken)?;
    log(
        db,
        org::Action::MailRestart,
        a.address.clone(),
        a.state.to_string(),
        SetupOp::Restart.to_string(),
    );
    Ok("La próxima sincronización volverá a leer la ventana elegida")
}
/// Pausar, continuar o dar por terminada la descarga.
fn download(db: &Database, f: &org::Fields, op: SetupOp) -> Answer {
    if !manage() {
        return Err(Refusal::Forbidden.into());
    }
    let a = store()
        .account(f.id("id"))
        .filter(Account::active)
        .ok_or(Refusal::Missing)?;
    let first = !a.sync.ready;
    store()
        .edit_account(a.id, |a| match op {
            SetupOp::Pause => a.sync.paused = true,
            SetupOp::Resume => {
                a.sync.paused = false;
                // Seguir con la primera lectura es seguir hasta terminarla.
                a.sync.resume = first;
                a.sync.next = now().max(a.sync.quota_until);
            }
            // Lo descargado se queda; solo se deja de traer lo antiguo.
            _ => {
                a.sync.paused = false;
                a.sync.cut = first;
                a.sync.resume = first;
                a.sync.next = now().max(a.sync.quota_until);
            }
        })
        .map_err(|_| Refusal::Broken)?;
    log(
        db,
        org::Action::MailSync,
        a.address.clone(),
        String::new(),
        op.to_string(),
    );
    Ok(match op {
        SetupOp::Pause => "Sincronización en pausa. Lo descargado se conserva",
        SetupOp::Resume => "La sincronización continúa en segundo plano",
        _ => "La descarga del historial termina aquí. Desde ahora solo entra lo nuevo",
    })
}
