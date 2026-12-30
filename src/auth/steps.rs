//! Los pasos para entrar: el correo y la contraseña, el código de la aplicación y, la primera vez,
//! vincularla. Cada paso dice qué toca después; de las páginas y las cabeceras se ocupa `pages`.
use super::*;
use org::{InviteKind, Status, User};

choices! {
    /// Lo que pide el formulario de acceso. Sin nada, trae el código del segundo paso.
    pub enum Ask {
        /// El primer paso.
        Enter = "entrar",
        /// Una contraseña para quien todavía no la tiene.
        Create = "crear",
        /// Otra para quien la ha olvidado.
        Forgot = "olvido",
        /// Vincular otra aplicación con un código de recuperación.
        Replace = "replace",
        /// Entrar sin vincularla todavía. Solo en una instalación de prueba.
        Later = "luego",
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Typed {
    pub(super) action: Ask,
    pub(super) correo: String,
    pub(super) clave: String,
    pub(super) clave2: String,
    pub(super) code: String,
    pub(super) recuperacion: String,
    pub(super) ticket: String,
    // Lo que se pregunta además a quien estrena la instalación.
    pub(super) nivel: String,
    pub(super) nombre: String,
    pub(super) empresa: String,
    pub(super) actividad: String,
    pub(super) ir: String,
}
impl Typed {
    fn chosen(&self) -> [&str; 2] {
        [&self.clave, &self.clave2]
    }
}
/// Desde dónde se intenta entrar.
pub(super) struct Door {
    /// Quién dice la red privada que es. Nada si se entra por internet.
    pub net: Option<String>,
    /// La señal que dejó en este navegador una entrada anterior.
    pub seen: String,
    pub device: String,
}
impl Door {
    /// La persona de ese correo, si puede entrar y es quien dice la red.
    fn person(&self, email: &str) -> Option<User> {
        let live = org::live();
        let u = live.org.by_login(email.trim())?;
        (self.fits(&u.login) && live.org.standing(u) == Status::Active).then(|| u.clone())
    }
    /// En la red privada, cada uno entra solo con su propia identidad.
    pub fn fits(&self, login: &str) -> bool {
        self.net
            .as_deref()
            .is_none_or(|n| n.eq_ignore_ascii_case(login))
    }
}
/// Lo que se enseña a continuación.
pub(super) enum Screen {
    Enter,
    /// Elegir la primera contraseña.
    Create,
    Forgot,
    Code {
        ticket: String,
    },
    /// Una aplicación por vincular: falta comprobar su primer código.
    Link {
        ticket: String,
        /// El QR, ya dibujado.
        svg: String,
        /// Lo mismo, para escribirlo a mano.
        secret: String,
        /// Y para abrirlo con la aplicación desde el propio móvil.
        url: String,
        /// ¿Se puede dejar para luego?
        later: bool,
    },
    /// La del enlace con el que ha llegado.
    Invite,
}
/// En qué queda un paso.
pub(super) enum Outcome {
    /// Demasiados intentos: hay que esperar.
    Paused,
    /// Falta algo, o hay que corregirlo: el motivo va con la pantalla.
    Show(Screen, Option<&'static str>),
    /// Dentro. Trae códigos de recuperación si se acaba de vincular la aplicación.
    Enter {
        token: String,
        /// La señal con la que se reconocerá este navegador.
        trust: String,
        recovery: Vec<String>,
    },
}
impl Outcome {
    fn wrong(screen: Screen, why: &'static str) -> Answer<Self> {
        Ok(Outcome::Show(screen, Some(why)))
    }
    fn next(screen: Screen) -> Answer<Self> {
        Ok(Outcome::Show(screen, None))
    }
}
/// Sin aplicación y en internet: se demuestra quién es con algo que solo se consigue en el servidor.
const BARE: &str = "Esta cuenta aún no tiene la aplicación del móvil, y aquí no se entra sin ella. Pide un enlace a quien administra el CRM; si eres tú, créalo en el servidor con «pulsepyme enlace».";
const LATE: &str = "Ha pasado demasiado tiempo o has empezado en otra ventana. Vuelve a empezar.";
const AGAIN: &str = "Ha pasado demasiado tiempo o has empezado en otra ventana. Tu enlace sigue valiendo: elige otra vez la contraseña.";
const CODE: &str = "Ese código no vale. Espera a que la aplicación enseñe el siguiente.";
const SPARE: &str = "Ese código de recuperación no vale o ya se ha usado.";

/// Seis cifras, aunque se escriban separadas.
fn digits(code: &str) -> String {
    code.chars().filter(|c| !c.is_whitespace()).collect()
}
/// Por qué no se admite la contraseña elegida, escrita dos veces, para entrar con ese correo.
fn weak([one, two]: [&str; 2], email: &str) -> Option<&'static str> {
    let email = email.trim();
    let name = email.split('@').next().unwrap_or_default();
    let company = control::current().name.clone();
    secret::weak(one, two, &[email, name, &company])
}
fn note(user: &str, what: &str) {
    let live = org::live();
    let tag = live.org.by_login(user).map(User::tag);
    if let Some(db) = crate::store::DB.get() {
        let tag = tag.unwrap_or_else(|| user.to_owned());
        let draft = org::Draft::new(org::Action::Password, tag).change("", what);
        org::record(db, user, org::Origin::Interface, draft)
    }
}
impl Account {
    /// Gasta un código de recuperación. No, si no es uno de los suyos.
    fn spend(&mut self, code: &str) -> bool {
        let before = self.recovery.len();
        self.recovery.retain(|s| *s != digest(code.trim()));
        before != self.recovery.len()
    }
    /// Gasta un código de la aplicación.
    fn accept(&mut self, user: &str, code: &str) -> Answer<bool> {
        let now = Utc::now().timestamp() as u64;
        let last = step(user, &self.seed, self.last, &digits(code), now)?;
        self.last = last.unwrap_or(self.last);
        Ok(last.is_some())
    }
}
fn spares() -> Answer<Vec<String>> {
    (0..8).map(|_| Ok(B64.encode(random::<15>()?))).collect()
}
fn prints(codes: &[String]) -> Vec<String> {
    codes.iter().map(|s| digest(s)).collect()
}
impl Access {
    fn lock(&self) -> Answer<std::sync::MutexGuard<'_, StateData>> {
        self.data.lock().map_err(|_| Unavailable)
    }
    /// Espera un cálculo de contraseña. Si no se ha podido hacer, devuelve el intento: no era un fallo.
    async fn turn<T>(&self, b: &Bucket, work: impl Future<Output = Answer<T>>) -> Answer<T> {
        let done = work.await;
        if done.is_err() {
            self.lock()?.release(b)
        }
        done
    }
    /// Lo primero que se enseña a quien no ha entrado.
    pub(super) fn first(&self, door: &Door) -> Answer<Screen> {
        let Some(user) = door.net.as_deref().and_then(|n| door.person(n)) else {
            return Ok(Screen::Enter);
        };
        Ok(match self.account(&user.login)? {
            None => Screen::Create,
            Some(_) => Screen::Enter,
        })
    }
    pub(super) async fn answer(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        match f.action {
            Ask::Enter => self.enter(door, f).await,
            Ask::Create => self.create(door, f).await,
            Ask::Forgot => self.forgot(door, f).await,
            Ask::Replace => self.replace(door, f),
            Ask::Later => self.later(door, f),
            Ask::Unknown => self.code(door, f),
        }
    }
    /// Correo y contraseña. Lo que se contesta y lo que se tarda son iguales si el correo no existe.
    async fn enter(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        const WRONG: &str = "El correo o la contraseña no son correctos.";
        let user = door.person(&f.correo).map(|u| u.login);
        let bucket = self.bucket(&f.correo, user.as_deref(), door);
        let hash = |user: &Option<String>| -> Answer<String> {
            let account = user.as_deref().map(|u| self.account(u)).transpose()?;
            Ok(account.flatten().map(|a| a.password).unwrap_or_default())
        };
        if !self.attempt(&mut *self.lock()?, &bucket) {
            return Ok(Outcome::Paused);
        }
        let stored = hash(&user)?;
        let check = secret::verify(f.clave.clone(), stored.clone());
        let good = self.turn(&bucket, check).await?;
        // Mientras se comprobaba se le ha podido cambiar la contraseña o cerrar el acceso.
        let same = door.person(&f.correo).map(|u| u.login) == user && hash(&user)? == stored;
        let Some(user) = user.filter(|_| good && same) else {
            return Outcome::wrong(Screen::Enter, WRONG);
        };
        let mut d = self.lock()?;
        // Le falta la aplicación: la dejó para luego en una instalación de prueba. Si sigue siéndolo,
        // entra. En la red privada, que dice quién es, primero la vincula. En internet no se le ofrece: quien
        // supiera la contraseña vincularía su propio móvil y se quedaría la cuenta.
        let bare = self.account(&user)?.filter(|a| !a.linked());
        d.release(&bucket);
        match bare {
            Some(_) if org::local() => self.inside(d, &user, door, &bucket, vec![]),
            Some(a) if org::private() => d.link(&user, a.password, Some(a.last), None),
            Some(_) => Outcome::wrong(Screen::Enter, BARE),
            None => {
                let ticket = d.wait(&user, Stage::Code)?;
                Outcome::next(Screen::Code { ticket })
            }
        }
    }
    /// La primera contraseña de quien ya está identificado por la red privada. Después vincula la
    /// aplicación.
    async fn create(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        let Some(user) = door.net.as_deref().and_then(|n| door.person(n)) else {
            return Outcome::wrong(Screen::Enter, "Pide un enlace a quien administra el CRM.");
        };
        let user = user.login;
        if self.account(&user)?.is_some() {
            return Outcome::wrong(Screen::Enter, "Ya tienes contraseña. Entra con ella.");
        }
        if let Some(why) = weak(f.chosen(), &user) {
            return Outcome::wrong(Screen::Create, why);
        }
        let bucket = self.bucket(&user, Some(&user), door);
        if !self.attempt(&mut *self.lock()?, &bucket) {
            return Ok(Outcome::Paused);
        }
        let password = self.turn(&bucket, secret::hash(f.clave.clone())).await?;
        let mut d = self.lock()?;
        if self.account(&user)?.is_some() {
            return Outcome::wrong(Screen::Enter, LATE);
        }
        d.release(&bucket);
        d.link(&user, password, None, None)
    }
    /// Otra contraseña para quien la ha olvidado: con un código de su aplicación y otro de
    /// recuperación. Lo que se contesta es igual si el correo no existe.
    async fn forgot(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        const WRONG: &str =
            "Alguno de los datos no es correcto. Repasa el correo y los dos códigos.";
        if let Some(why) = weak(f.chosen(), &f.correo) {
            return Outcome::wrong(Screen::Forgot, why);
        }
        let user = door.person(&f.correo).map(|u| u.login);
        let bucket = self.bucket(&f.correo, user.as_deref(), door);
        if !self.attempt(&mut *self.lock()?, &bucket) {
            return Ok(Outcome::Paused);
        }
        let password = self.turn(&bucket, secret::hash(f.clave.clone())).await?;
        let mut d = self.lock()?;
        let still = door.person(&f.correo).map(|u| u.login) == user;
        let account = user.as_deref().map(|u| self.account(u)).transpose()?;
        let (Some(user), Some(mut a), true) = (user, account.flatten(), still) else {
            return Outcome::wrong(Screen::Forgot, WRONG);
        };
        // Hacen falta los dos: con uno solo no se gasta ninguno.
        if !a.accept(&user, &f.code)? || !a.spend(&f.recuperacion) {
            return Outcome::wrong(Screen::Forgot, WRONG);
        }
        self.renew(&mut d, &user, a, password)?;
        note(&user, "Contraseña nueva con un código de recuperación");
        self.inside(d, &user, door, &bucket, vec![])
    }
    /// Quien ha perdido el móvil, ya con la contraseña comprobada: gasta un código de recuperación y
    /// vincula otra aplicación. Hasta que lo haga sigue valiendo la de antes.
    fn replace(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        let mut d = self.lock()?;
        let Some((user, Stage::Code)) = d.waiting(&f.ticket, door) else {
            return Outcome::wrong(Screen::Enter, LATE);
        };
        let bucket = self.bucket(&user, Some(&user), door);
        if !self.attempt(&mut d, &bucket) {
            return Ok(Outcome::Paused);
        }
        let Some(mut a) = self.account(&user)? else {
            return Outcome::wrong(Screen::Enter, LATE);
        };
        if !a.spend(&f.code) {
            let ticket = f.ticket.clone();
            return Outcome::wrong(Screen::Code { ticket }, SPARE);
        }
        self.store(&user, &a)?;
        d.close(&user, None);
        d.release(&bucket);
        d.link(&user, a.password, Some(a.last), None)
    }
    /// El código de la aplicación: el de cada entrada o el primero de una recién vinculada.
    pub(super) fn code(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        let mut d = self.lock()?;
        let Some((user, stage)) = d.waiting(&f.ticket, door) else {
            return Outcome::wrong(Screen::Enter, LATE);
        };
        let ticket = f.ticket.clone();
        let bucket = match &stage {
            Stage::Code => self.bucket(&user, Some(&user), door),
            // Quien tiene el QR delante ya ha demostrado quién es: lo que fallen otros no le cuenta.
            Stage::Link { .. } => Bucket::inside(&user, &ticket),
        };
        if !self.attempt(&mut d, &bucket) {
            return Ok(Outcome::Paused);
        }
        let account = self.account(&user)?;
        match stage {
            Stage::Code => {
                let Some(mut a) = account else {
                    return Outcome::wrong(Screen::Enter, LATE);
                };
                if !a.accept(&user, &f.code)? {
                    return Outcome::wrong(Screen::Code { ticket }, CODE);
                }
                self.store(&user, &a)?;
                d.pending.remove(&ticket);
                self.inside(d, &user, door, &bucket, vec![])
            }
            Stage::Link {
                seed,
                password,
                prior,
                invite,
            } => {
                if account.as_ref().map(|a| a.last) != prior {
                    return Outcome::wrong(Screen::Enter, LATE);
                }
                let later = later(&invite);
                let recovery = spares()?;
                let mut a = Account {
                    seed,
                    last: 0,
                    recovery: prints(&recovery),
                    password,
                    changed: org::now(),
                };
                if !a.accept(&user, &f.code)? {
                    return Outcome::wrong(drawn(&user, &a.seed, ticket, later)?, CODE);
                }
                self.store(&user, &a)?;
                if let Some(invite) = invite {
                    self.spend(&user, &invite, account)?;
                }
                d.close(&user, None);
                self.inside(d, &user, door, &bucket, recovery)
            }
        }
    }
    /// Entrar sin vincular todavía la aplicación. Solo en una instalación de prueba y solo quien llega
    /// con un enlace: a quien ya la tiene no se la quita nada de lo que se hace con su contraseña.
    pub(super) fn later(&self, door: &Door, f: &Typed) -> Answer<Outcome> {
        let d = self.lock()?;
        let Some((
            user,
            Stage::Link {
                password,
                prior,
                invite: Some(invite),
                ..
            },
        )) = d.waiting(&f.ticket, door).filter(|_| org::local())
        else {
            return Outcome::wrong(Screen::Enter, LATE);
        };
        self.bare(d, door, &user, password, prior, &invite)
    }
    /// Guarda una cuenta con contraseña y sin aplicación, gasta su enlace y entra.
    fn bare(
        &self,
        mut d: std::sync::MutexGuard<'_, StateData>,
        door: &Door,
        user: &str,
        password: String,
        prior: Option<u64>,
        invite: &Invited,
    ) -> Answer<Outcome> {
        let before = self.account(user)?;
        if !org::local() || before.as_ref().map(|a| a.last) != prior {
            return Outcome::wrong(Screen::Enter, LATE);
        }
        let a = Account {
            seed: vec![],
            last: 0,
            recovery: vec![],
            password,
            changed: org::now(),
        };
        self.store(user, &a)?;
        self.spend(user, invite, before)?;
        d.close(user, None);
        let bucket = Bucket::inside(user, &digest(&invite.link));
        self.inside(d, user, door, &bucket, vec![])
    }
    /// Gasta el enlace con el que ha llegado. Si no se puede, la cuenta se queda como estaba.
    fn spend(&self, user: &str, invite: &Invited, before: Option<Account>) -> Answer<()> {
        let db = crate::store::DB.get();
        let new = invite.founder.as_ref().map(|who| (user, who));
        if db.is_some_and(|db| org::redeem(db, &invite.link, new)) {
            return Ok(());
        }
        match before {
            Some(a) => self.store(user, &a)?,
            None => self.erase(user).map_err(|_| Unavailable)?,
        }
        Err(Unavailable)
    }
    /// Los pasos de un enlace: elegir contraseña y vincular la aplicación o, si solo era para la
    /// contraseña, confirmarlo con un código de la que ya tiene. `founder`: quien estrena la instalación y si
    /// entra ya sin vincularla, que solo puede ser en una de prueba.
    pub(super) async fn join(
        &self,
        door: &Door,
        (user, kind): (&str, InviteKind),
        link: &str,
        f: &Typed,
        founder: Option<(org::Founder, bool)>,
    ) -> Answer<Outcome> {
        if !f.ticket.is_empty() {
            let done = match f.action {
                Ask::Later => self.later(door, f),
                _ => self.code(door, f),
            }?;
            // Su contraseña todavía no se ha guardado: en la entrada no le valdría, y el enlace sigue sirviendo.
            return match done {
                Outcome::Show(Screen::Enter, _) => Outcome::wrong(Screen::Invite, AGAIN),
                done => Ok(done),
            };
        }
        if let Some(why) = weak(f.chosen(), user) {
            return Outcome::wrong(Screen::Invite, why);
        }
        // El enlace solo lo tiene esa persona: quien pruebe con su correo no la deja en pausa.
        let bucket = Bucket::inside(user, &digest(link));
        let known = kind == InviteKind::Password;
        if known && !self.attempt(&mut *self.lock()?, &bucket) {
            return Ok(Outcome::Paused);
        }
        let password = self.turn(&bucket, secret::hash(f.clave.clone())).await?;
        let mut d = self.lock()?;
        let mut before = self.account(user)?;
        let (founder, straight) = founder.unzip();
        let invite = Invited {
            link: link.to_owned(),
            founder,
        };
        if !known {
            let prior = before.map(|a| a.last);
            if straight == Some(true) && org::local() {
                return self.bare(d, door, user, password, prior, &invite);
            }
            return d.link(user, password, prior, Some(invite));
        }
        let Some(mut a) = before.clone().filter(Account::linked) else {
            return Outcome::wrong(
                Screen::Invite,
                "Todavía no tienes una aplicación vinculada. Pide que te restablezcan el acceso.",
            );
        };
        if !a.accept(user, &f.code)? {
            return Outcome::wrong(Screen::Invite, CODE);
        }
        // Si hay que dejarla como estaba, el código queda gastado igualmente.
        if let Some(old) = &mut before {
            old.last = a.last
        }
        self.renew(&mut d, user, a, password)?;
        self.spend(user, &invite, before)?;
        self.inside(d, user, door, &bucket, vec![])
    }
    /// Guarda una contraseña nueva y cierra lo que hubiera abierto con la de antes.
    fn renew(&self, d: &mut StateData, user: &str, mut a: Account, password: String) -> Answer<()> {
        a.password = password;
        a.changed = org::now();
        self.store(user, &a)?;
        d.close(user, None);
        Ok(())
    }
    /// Abre la sesión: el correo, la contraseña y, si tiene aplicación, el código ya están comprobados.
    fn inside(
        &self,
        mut d: std::sync::MutexGuard<'_, StateData>,
        user: &str,
        door: &Door,
        bucket: &Bucket,
        recovery: Vec<String>,
    ) -> Answer<Outcome> {
        d.attempts.remove(&bucket.key);
        let token = B64.encode(random::<32>()?);
        d.sessions.insert(
            digest(&token),
            Session {
                user: user.to_owned(),
                born: Instant::now(),
                seen: Instant::now(),
                id: B64.encode(random::<9>()?),
                started: Utc::now().timestamp(),
                device: door.device.clone(),
                proved: Instant::now(),
            },
        );
        drop(d);
        if let Some(db) = crate::store::DB.get() {
            let how = if self.without(user) {
                "contraseña, sin doble factor"
            } else {
                "contraseña y doble factor"
            };
            org::touch(db, user, how)
        }
        Ok(Outcome::Enter {
            token,
            trust: self.sign(user)?,
            recovery,
        })
    }

    // ── Desde dentro ──

    /// Cambia la contraseña de quien ya ha entrado y cierra sus otras sesiones. Si algo no vale,
    /// dice qué campo y por qué.
    pub(super) async fn change(
        &self,
        user: &str,
        key: &str,
        current: String,
        chosen: [&str; 2],
    ) -> Answer<Result<(), (&'static str, &'static str)>> {
        if let Some(why) = weak(chosen, user) {
            return Ok(Err(("clave", why)));
        }
        let bucket = Bucket::inside(user, key);
        if !self.attempt(&mut *self.lock()?, &bucket) {
            return Ok(Err(("actual", "Demasiados intentos. Espera cinco minutos")));
        }
        let Some(a) = self.account(user)? else {
            return Err(Unavailable);
        };
        let check = secret::verify(current, a.password.clone());
        if !self.turn(&bucket, check).await? {
            return Ok(Err(("actual", "No es tu contraseña actual")));
        }
        let hash = secret::hash(chosen[0].to_owned());
        let password = self.turn(&bucket, hash).await?;
        let mut d = self.lock()?;
        // Entre medias se le ha podido cerrar la sesión o cambiar la contraseña desde otro sitio.
        let now = self.account(user)?.filter(|n| n.password == a.password);
        let (Some(mut now), true) = (now, d.sessions.contains_key(key)) else {
            return Err(Unavailable);
        };
        now.password = password;
        now.changed = org::now();
        self.store(user, &now)?;
        d.attempts.remove(&bucket.key);
        d.close(user, Some(key));
        drop(d);
        note(user, "Contraseña cambiada desde su cuenta");
        Ok(Ok(()))
    }
    /// Vincular la aplicación que se dejó para luego. Hasta que se compruebe su primer código todo sigue
    /// igual. Nada, si ya tiene una.
    pub(super) fn protect(&self, user: &str) -> Answer<Option<Outcome>> {
        let mut d = self.lock()?;
        let Some(a) = self.account(user)?.filter(|a| !a.linked()) else {
            return Ok(None);
        };
        d.link(user, a.password, Some(a.last), None).map(Some)
    }
    /// Códigos de recuperación nuevos: los de antes dejan de valer.
    pub(super) fn respare(&self, user: &str) -> Answer<Vec<String>> {
        let _d = self.lock()?;
        let mut a = (self.account(user)?.filter(Account::linked)).ok_or(Unavailable)?;
        let codes = spares()?;
        a.recovery = prints(&codes);
        self.store(user, &a)?;
        note(user, "Códigos de recuperación nuevos");
        Ok(codes)
    }
}
impl StateData {
    /// Devuelve el intento apartado: no era un fallo.
    fn release(&mut self, b: &Bucket) {
        if let Some(v) = self.attempts.get_mut(&b.key) {
            v.pop();
        }
    }
    /// Deja a alguien a mitad de entrar y da con qué seguir.
    fn wait(&mut self, user: &str, stage: Stage) -> Answer<String> {
        let ticket = B64.encode(random::<32>()?);
        self.pending.retain(|_, p| p.fresh());
        let p = Pending {
            user: user.to_owned(),
            issued: Instant::now(),
            stage,
        };
        self.pending.insert(ticket.clone(), p);
        Ok(ticket)
    }
    /// Quién espera con ese pase y en qué paso, si puede seguir.
    fn waiting(&self, ticket: &str, door: &Door) -> Option<(String, Stage)> {
        let p = self.pending.get(ticket).filter(|p| p.fresh())?;
        let ok = match &p.stage {
            Stage::Link {
                invite: Some(i), ..
            } => org::invitation(&i.link)
                .is_some_and(|(u, kind)| kind == InviteKind::Found || u.login == p.user),
            _ => door.person(&p.user).is_some(),
        };
        (ok && door.fits(&p.user)).then(|| (p.user.clone(), p.stage.clone()))
    }
    /// Una aplicación por vincular, con su QR.
    fn link(
        &mut self,
        user: &str,
        password: String,
        prior: Option<u64>,
        invite: Option<Invited>,
    ) -> Answer<Outcome> {
        let seed = random::<20>()?.to_vec();
        let later = later(&invite);
        // Solo una a la vez: si se empieza de nuevo, el QR anterior deja de valer.
        self.pending.retain(|_, p| p.user != user);
        let stage = Stage::Link {
            seed: seed.clone(),
            password,
            prior,
            invite,
        };
        let ticket = self.wait(user, stage)?;
        Outcome::next(drawn(user, &seed, ticket, later)?)
    }
}
/// ¿Se puede entrar sin vincular la aplicación todavía? Solo en una instalación de prueba, con enlace.
fn later(invite: &Option<Invited>) -> bool {
    org::local() && invite.is_some()
}
fn drawn(user: &str, seed: &[u8], ticket: String, later: bool) -> Answer<Screen> {
    let t = totp(user, seed)?;
    let svg = qrcode::QrCode::new(t.get_url())
        .map_err(|_| Unavailable)?
        .render::<qrcode::render::svg::Color>()
        .build();
    Ok(Screen::Link {
        ticket,
        svg,
        secret: t.get_secret_base32(),
        url: t.get_url(),
        later,
    })
}
