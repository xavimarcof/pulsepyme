//! Conectar la IA paso a paso, para quien no sabe qué es una clave: se guarda, se comprueba y se le hace
//! una pregunta de una palabra. Una clave buena puede no servir para nada si la cuenta no tiene saldo, y eso
//! solo se ve preguntando.
use super::*;
use dashboard::control;

const ASK: &str = "Contesta solo con esta palabra: hola";

choices! {
    /// Qué falta para que conteste. Va en la dirección de la página, así que no lleva nada escrito por nadie.
    pub(super) enum Trouble {
        /// Lo pegado no puede ser una clave.
        Key = "clave",
        Address = "direccion",
        Auth = "acceso",
        Credit = "saldo",
        Limit = "espera",
        /// No deja usar el modelo elegido.
        Model = "modelo",
        /// Todo va bien, pero hay que decir qué modelo se usa.
        Choose = "elegir",
        /// El servidor propio no tiene ninguno.
        Empty = "vacio",
        Network = "red",
        Format = "respuesta",
        /// Lo impiden los límites de la empresa, no el proveedor.
        Cap = "tope",
        Failed = "guardar",
    }
}
impl From<KeyState> for Trouble {
    fn from(s: KeyState) -> Self {
        match s {
            KeyState::Auth => Trouble::Auth,
            KeyState::Credit => Trouble::Credit,
            KeyState::Limit => Trouble::Limit,
            KeyState::Model => Trouble::Model,
            KeyState::Format => Trouble::Format,
            _ => Trouble::Network,
        }
    }
}
/// ¿Hay ya una IA que conteste? Alguna de la lista de la empresa, comprobada y con modelo.
pub fn ready() -> bool {
    answers().is_some()
}
/// Quién contesta: la clave del proveedor y el modelo que se le pide.
pub(super) fn answers() -> Option<(String, String)> {
    let d = data();
    d.chain(None).into_iter().find_map(|p| {
        let k = d.keys.get(&p.provider)?;
        let model = if p.model.is_empty() {
            &k.model
        } else {
            &p.model
        };
        (k.state == KeyState::Ok && !model.is_empty()).then(|| (p.provider.clone(), model.clone()))
    })
}
/// Lo pone el primero de la lista de la empresa, y a los que hubiera, detrás.
pub(super) fn lead(key: &str) -> Check<()> {
    edit(|d| {
        if !d.has(key) {
            return Err("Conecta primero ese proveedor");
        }
        let first = d.order.iter().position(|p| p.provider == key);
        let pick = first.map_or_else(
            || Pick {
                provider: key.into(),
                ..Default::default()
            },
            |n| d.order.remove(n),
        );
        d.order.insert(0, pick);
        d.order.truncate(PLACES);
        d.covering.clear();
        Ok(())
    })
}
/// Guarda, comprueba y pregunta. Sin clave escrita, vale la que ya estuviera guardada: quien ha ido a
/// recargar la cuenta no tiene que volver a pegarla.
pub(super) async fn connect(db: &Database, p: &Provider, f: &org::Fields) -> Result<(), Trouble> {
    let key = p.clave.as_str();
    let (secret, address, model) = (f.get("clave").trim(), f.get("url"), f.get("modelo"));
    let kept = data().keys.get(key).cloned();
    let url = p.address(address).map_err(|_| Trouble::Address)?;
    let free = f.get("gratis") == "si";
    if kept.is_some_and(|k| secret.is_empty() && k.url == url) {
        edit(|d| {
            d.keys.get_mut(key).ok_or(FAIL)?.free = free && p.may_be_free();
            Ok(())
        })
        .map_err(|_| Trouble::Failed)?;
    } else {
        keep_key(key, secret, address, free).map_err(|_| Trouble::Key)?;
        org::record(
            db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(org::Action::AiKey, p.nombre.clone()).change("", "clave guardada"),
        );
    }
    if !model.is_empty() {
        if !model_ok(model) {
            return Err(Trouble::Model);
        }
        edit(|d| {
            d.keys.get_mut(key).ok_or(FAIL)?.model = model.to_owned();
            d.remodel();
            Ok(())
        })
        .map_err(|_| Trouble::Failed)?;
    }
    probe(key).await.map_err(|_| Trouble::Failed)?;
    let k = data().keys.get(key).cloned().ok_or(Trouble::Failed)?;
    if k.state != KeyState::Ok {
        return Err(k.state.into());
    }
    if k.model.is_empty() {
        return Err(if k.models.is_empty() {
            Trouble::Empty
        } else {
            Trouble::Choose
        });
    }
    greet(db, key).await?;
    // Si no contestaba nadie, contesta este y nadie más: los que se intentaron antes sin éxito no se quedan
    // de reserva sin que se diga. Si ya contestaba otro, quién va primero lo decide la persona.
    if answers().is_none() {
        edit(|d| {
            d.order = vec![Pick {
                provider: key.into(),
                ..Default::default()
            }];
            d.covering.clear();
            Ok(())
        })
        .map_err(|_| Trouble::Failed)?
    }
    Ok(())
}
/// La pregunta de una palabra. Cuenta para los límites como cualquier otra.
async fn greet(db: &Database, key: &str) -> Result<(), Trouble> {
    let api = resolve(key, "").map_err(|_| Trouble::Model)?;
    let held = control::reserve(
        db,
        "Prueba de conexión",
        !data().free(&Pick {
            provider: key.into(),
            ..Default::default()
        }),
    )
    .map_err(|_| Trouble::Cap)?;
    let state = match bots::send(&api, ASK).await {
        Ok((_, used)) => {
            let cost = precios::cost(provider(key), &api.model, &used);
            control::settle(db, held, &used, cost);
            KeyState::Ok
        }
        // Ha contestado: que lo haya hecho raro no quita que esté conectada.
        Err(fault) if fault.state == KeyState::Format => KeyState::Ok,
        Err(fault) => fault.state,
    };
    edit(|d| {
        let place = |k: &Key| provider(key).map(|p| p.place(&k.url).write);
        let same = |k: &&mut Key| k.secret == api.secret && place(k).as_ref() == Some(&api.url);
        if let Some(k) = d.keys.get_mut(key).filter(same) {
            k.state = state;
            k.checked = Utc::now().timestamp()
        }
        Ok(())
    })
    .map_err(|_| Trouble::Failed)?;
    if state == KeyState::Ok {
        Ok(())
    } else {
        Err(state.into())
    }
}
