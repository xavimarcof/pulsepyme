//! Ajustes → Inteligencia artificial: los proveedores, sus claves y para qué se usa cada uno.
use super::*;
use web::esc;

mod alta;
mod order;
pub use alta::{attempt, connect_block, start};

const PAGE: &str = "/crm/ajustes/ia";
fn when(t: i64) -> String {
    if t == 0 { "Nunca".into() } else { dates::at(t) }
}
fn models(p: &Provider, k: Option<&Key>, name: &str, current: &str, hint: &str) -> String {
    let list: Vec<&String> = k.filter(|k| !k.models.is_empty()).map_or_else(
        || p.sugeridos.iter().collect(),
        |k| k.models.iter().collect(),
    );
    let id = format!("mod-{}-{name}", p.clave);
    let options: String = list
        .iter()
        .take(600)
        .map(|m| format!("<option value='{}'>", esc(m)))
        .collect();
    format!(
        "<input name={name} list='{id}' maxlength=160 value='{}' placeholder='{hint}' autocapitalize=none spellcheck=false><datalist id='{id}'>{options}</datalist>",
        esc(current)
    )
}
/// Qué pasa con lo que usa una clave cuando se retira.
fn after_removal(key: &str) -> String {
    let mut d = data();
    d.keys.remove(key);
    let kept = d.order.iter().any(|p| d.has(&p.provider));
    d.settle();
    match d.order.first() {
        Some(_) if kept => "Lo que la usa pasará a la lista de la empresa".into(),
        Some(p) => format!(
            "No queda nadie más en la lista: contestará {}",
            esc(name_of(&p.provider))
        ),
        None => "Es la única conectada: la IA dejará de contestar hasta que conectes otra".into(),
    }
}
/// Un proveedor conectado. Los demás se eligen y se conectan en `alta`.
fn card(p: &Provider, k: &Key, pause: Option<&Pause>, edit: bool) -> String {
    // Lo último que se sabe es la pausa: la clave pudo comprobarse antes de quedarse sin saldo.
    let (tone, label) = pause.map(order::tone).unwrap_or(match k.state {
        KeyState::Ok if k.model.is_empty() => ("warn dot", "Elige un modelo"),
        KeyState::Ok => ("ok dot", "Conectado"),
        KeyState::Unchecked => ("warn dot", "Sin comprobar"),
        KeyState::Limit | KeyState::Credit => ("warn dot", "Requiere atención"),
        KeyState::Auth
        | KeyState::Model
        | KeyState::Format
        | KeyState::Network
        | KeyState::Other(_) => ("danger dot", "Error de conexión"),
    });
    let row = |name: &str, value: &str| {
        if value.is_empty() {
            String::new()
        } else {
            format!("<dt>{name}<dd>{}", esc(value))
        }
    };
    let info = format!(
        "<dl class=kv>{}<dt>Modelo<dd>{}<dt>Modelos disponibles<dd>{}<dt>Última comprobación<dd>{} · {}{}<dt>Guardado<dd>{}</dl>",
        row("Dirección", &k.url),
        if k.model.is_empty() {
            "Sin elegir".into()
        } else {
            esc(&k.model)
        },
        if k.models.is_empty() {
            "Sin consultar".into()
        } else {
            k.models.len().to_string()
        },
        when(k.checked),
        k.state.explain(),
        row("Consumo", &k.usage),
        when(k.saved)
    );
    let paused = pause.map_or(String::new(), |pause| {
        format!(
            "<p>{}</p>{}",
            order::why(pause),
            if edit {
                order::release(&p.clave)
            } else {
                String::new()
            }
        )
    });
    let limits = if p.limites.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=mhint>{}{}</p>",
            ui::icon("gauge"),
            esc(&p.limites)
        )
    };
    let notes: String = p
        .avisos
        .iter()
        .map(|s| format!("<p class=mhint>{}{}</p>", ui::icon("info"), esc(s)))
        .collect();
    let form = format!(
        "<form method=post action='{PAGE}' class=wform autocomplete=off><input type=hidden name=p value='{}'>",
        p.clave
    );
    let key_form = format!(
        "{form}{}{}{}<button class=primary name=op value={} data-busy='Comprobando la clave…'>Guardar y comprobar</button><p class=mhint>{}La comprobación pide la lista de modelos: no genera texto ni tiene coste.</p></form>{}",
        alta::address(p, Some(k)),
        alta::secret(p, p.local),
        alta::free(p, Some(k)),
        IaOp::Key,
        ui::icon("lock"),
        if p.consola.is_empty() {
            String::new()
        } else {
            format!(
                "<p><a class=und href='{}' target=_blank rel='noopener noreferrer'>Crear una clave en {}</a></p>",
                esc(&p.consola),
                esc(&p.nombre)
            )
        }
    );
    let acts = if edit {
        format!(
            "{form}<label>Modelo predeterminado{}</label><div class=wacts><button name=op value={model}>Guardar modelo</button><button name=op value={test} data-busy='Comprobando…'>{}Probar conexión</button></div></form>\
             <details><summary>Datos, límites y privacidad</summary>{limits}{notes}</details>\
             <details><summary>{}</summary>{key_form}</details>\
             <details><summary>Desconectar</summary>{form}<label class=wide><input type=checkbox name=confirmar value=si required> Retirar {}. {gone}</label><button class=danger name=op value={remove}>Desconectar</button></form></details>",
            models(p, Some(k), "modelo", &k.model, "Elige un modelo"),
            ui::icon("refresh-cw"),
            if p.local {
                "Cambiar la dirección o la clave"
            } else {
                "Sustituir la clave"
            },
            if p.local { "este servidor" } else { "la clave" },
            model = IaOp::Model,
            test = IaOp::Test,
            remove = IaOp::Remove,
            gone = after_removal(&p.clave),
        )
    } else {
        format!("{limits}{notes}")
    };
    format!(
        "<article class='card icard' id='ia-{}'><header>{}<div><h3>{}</h3>{}</div></header>{paused}{info}{acts}</article>",
        p.clave,
        brand::logo(&p.logo, 36),
        esc(&p.nombre),
        ui::badge(tone, label),
    )
}
/// La IA sobre el correo: si está en marcha, quién podría recibirlo y dónde se autoriza.
fn mail_note() -> String {
    if mail_providers().is_empty() {
        return String::new();
    }
    let who = esc(&mail_names());
    let on = mail::ready() && mail::settings().ai;
    let state = if on && mail::rules::ai_current() {
        format!(
            "La IA sobre el correo está autorizada por la empresa. Pueden recibirlo: <b>{who}</b>."
        )
    } else if on {
        "La IA sobre el correo está parada hasta que se vuelva a autorizar.".into()
    } else {
        format!(
            "La IA sobre el correo está desactivada. Si la activas, podrían recibirlo: <b>{who}</b>."
        )
    };
    format!(
        "<p class=mhint>{}{state} Se autoriza aparte en <a href='/crm/ajustes/correo'>Correo</a>, y si cambias aquí la lista o su proveedor hay que volver a autorizarla.</p>",
        ui::icon("info")
    )
}
/// La autorización del correo era para otros proveedores: se dice arriba, donde se ha hecho el cambio.
fn mail_stopped() -> String {
    if !mail::ready() || !mail::settings().ai || mail::rules::ai_current() {
        return String::new();
    }
    if mail_providers().is_empty() {
        return format!(
            "<p class='mnote warn' role=status>{}La IA sobre el correo está parada: no hay ningún proveedor conectado.</p>",
            ui::icon("mail")
        );
    }
    format!(
        "<p class='mnote warn' role=status>{}La IA sobre el correo está parada: han cambiado los proveedores que pueden recibirlo. Ahora serían <b>{}</b>. Para usarla, vuelve a autorizarla en <a href='/crm/ajustes/correo'>Correo</a>.</p>",
        ui::icon("mail"),
        esc(&mail_names())
    )
}
pub async fn page(
    State(db): State<Db>,
    Query(q): Query<BTreeMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(M::Agentes, A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    let edit = may();
    let d = data();
    let (room, now) = (control::room(&db), Utc::now().timestamp());
    let cards: String = CATALOG
        .iter()
        .filter_map(|p| {
            Some(card(
                p,
                d.keys.get(&p.clave)?,
                pause(&p.clave).as_ref(),
                edit,
            ))
        })
        .collect();
    let cards = if cards.is_empty() {
        "<p>Todavía no hay ninguno.</p>".to_owned()
    } else {
        format!("<div class=igrid>{cards}</div>")
    };
    let more = if edit {
        alta::others(d.keys.is_empty())
    } else {
        String::new()
    };
    let rows = format!(
        "<ul class=iuses>{}<li class=soon>{}<div><b>Análisis de documentos</b><small>El CRM todavía no tiene una función que analice documentos con IA.</small></div>{}</li></ul>",
        order::uses(&d, room, now, edit),
        ui::icon("file-text"),
        ui::badge("", "Próximamente")
    );
    let uses = if edit {
        format!(
            "<form method=post action='{PAGE}' class=wform>{rows}<div class=wacts><button class=primary name=op value={}>Guardar</button></div></form>",
            IaOp::Uses
        )
    } else {
        rows
    };
    let notice = q.get("aviso").map_or(String::new(), |t| {
        format!("<p class=mnote role=status>{}</p>", esc(t))
    });
    Ok(Html(web::settings_page(&format!(
        "<style>{}{}{}</style>{}{notice}{}{}\
         <h2>Proveedores conectados</h2><p class=mnote>{}Las claves se guardan cifradas y no se vuelven a mostrar.</p>{}{cards}{more}\
         <h2>Qué proveedor usa cada función</h2><article class=card><p>Con «La lista de la empresa» contesta el orden de arriba. Si eliges un proveedor propio, se le pregunta primero y detrás va la lista.</p>{uses}{}</article><script>{}</script>",
        ui::MAIL.as_str(),
        integraciones::CSS.as_str(),
        alta::CSS,
        ui::header(
            "Ajustes",
            "Proveedores de IA",
            "Conecta proveedores, ponlos en orden y decide cuál usa cada función.",
            &format!(
                "<a class=btn href='/crm/ajustes/integraciones'>{}Integraciones</a>",
                ui::icon("plug")
            )
        ),
        mail_stopped(),
        order::section(&d, room, now, edit),
        ui::icon("lock"),
        alta::spending(&db),
        mail_note(),
        integraciones::SCRIPT,
    ))))
}
pub async fn save(
    State(db): State<Db>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let f = org::Fields(pairs);
    let p = f.get("p").to_owned();
    let text = change(&db, &p, &f).await.ok_or(StatusCode::BAD_REQUEST)?;
    let q: String = text
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    Ok(Redirect::to(&format!(
        "{}?aviso={q}{}",
        if f.get("centro") == "1" {
            integraciones::PAGE
        } else {
            PAGE
        },
        // El orden y las pausas están arriba del todo, junto al aviso.
        if p.is_empty() || IaOp::parse(f.get("op")) == IaOp::Release {
            String::new()
        } else {
            format!("#ia-{p}")
        }
    ))
    .into_response())
}
/// Última comprobación, dicha para una persona, con lo que hay que mirar si algo falla.
pub fn status(key: &str) -> String {
    let (state, at, model) = state(key).unwrap_or_default();
    let text = state.explain();
    if at == 0 {
        text.to_owned()
    } else if state == KeyState::Ok && model.is_empty() {
        format!("{text} el {}. Falta elegir el modelo", when(at))
    } else {
        format!("{text} · {}", when(at))
    }
}
/// Probar y desconectar desde el centro de integraciones, sin pasar por la otra pantalla.
pub fn tools(key: &str) -> String {
    let form = |class: &str| {
        format!(
            "<form method=post action='{PAGE}'{class}><input type=hidden name=p value='{key}'><input type=hidden name=centro value=1>"
        )
    };
    format!(
        "{}<button class=sm name=op value={test} data-busy='Comprobando…'>Probar conexión</button></form><details class=ioff><summary class='btn sm'>Desconectar</summary>{}<label class=wide><input type=checkbox name=confirmar value=si required> Retirar la clave. {gone}</label><button class='danger sm' name=op value={remove}>Desconectar</button></form></details>",
        form(""),
        form(" class=wform"),
        test = IaOp::Test,
        remove = IaOp::Remove,
        gone = after_removal(key),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn la_clave_no_sale_en_la_tarjeta() {
        let p = Provider {
            clave: "openai".into(),
            nombre: "OpenAI".into(),
            ..Default::default()
        };
        let k = Key {
            secret: "clave-CENTINELA".into(),
            state: KeyState::Ok,
            ..Default::default()
        };
        assert!(!card(&p, &k, None, true).contains("CENTINELA"));
    }
}
