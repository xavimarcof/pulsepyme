//! La pantalla de conectar la IA paso a paso. El bloque se puede poner dentro de otra página: el asistente
//! de primera vez lo usa tal cual.
use super::*;
use crate::ia::alta::{Trouble, answers, connect, lead};

pub(super) const CSS: &str = include_str!("alta.css");
/// Dónde se envía el formulario, y la pantalla cuando no va dentro de otra.
const HERE: &str = "/crm/ajustes/ia/conectar";
/// Qué proveedor se está conectando. En la dirección de la página que lleva el bloque.
const WHO: &str = "ia";
const WRONG: &str = "ia_falta";
/// En vez de un proveedor: volver a elegir aunque ya haya uno.
const PICK: &str = "elegir";
/// Que conteste este antes que los demás.
const FIRST: &str = "primero";
/// Cuántos se enseñan de cada clase antes de plegar los demás.
const FEW: usize = 4;

/// La misma página con otro paso. `here` puede traer ya su propia consulta.
fn step(here: &str, who: &str, wrong: &str) -> String {
    let mark = if here.contains('?') { '&' } else { '?' };
    let mut url = format!("{here}{mark}{WHO}={who}");
    if !wrong.is_empty() {
        url += &format!("&{WRONG}={wrong}")
    }
    url + "#conectar-ia"
}
/// Un texto del catálogo con sus enlaces, escritos como `[así](https://…)`.
fn linked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, tail)) = rest.split_once('[') {
        let link = tail.split_once("](").and_then(|(name, tail)| {
            let (url, after) = tail.split_once(')')?;
            url.starts_with("https://").then_some((name, url, after))
        });
        let Some((name, url, after)) = link else {
            break;
        };
        out += &format!(
            "{}<a href='{}' target=_blank rel='noopener noreferrer'>{}</a>",
            esc(before),
            esc(url),
            esc(name)
        );
        rest = after;
    }
    out + &esc(rest)
}
/// El bloque entero: elegir, seguir los pasos y el resultado.
///
/// Con `ia::ready()` se sabe si hace falta. `here` es la dirección de la página que lo lleva, que es adonde se vuelve; `q`, la consulta con la que se
/// ha pedido. Lleva su propio estilo y no necesita guion.
pub fn connect_block(db: &Database, here: &str, q: &BTreeMap<String, String>) -> String {
    let here = ui::safe(here);
    let who = q.get(WHO).map_or("", String::as_str);
    let body = if !may() {
        "<p class=mnote>La IA la conecta quien administra.</p>".into()
    } else if let Some(p) = provider(who) {
        let wrong = Trouble::parse(q.get(WRONG).map_or("", String::as_str));
        let d = data();
        let k = d.keys.get(who);
        let done = wrong == Trouble::Unknown
            && k.is_some_and(|k| k.state == KeyState::Ok && !k.model.is_empty());
        match k {
            Some(k) if done => connected_note(db, who, &k.model, here),
            _ => guide(p, k, wrong, here),
        }
    } else if let (Some((key, model)), true) = (answers(), who != PICK) {
        connected_note(db, &key, &model, here)
    } else {
        choose(here)
    };
    format!(
        "<style>{}</style><section class=aicon id=conectar-ia>{body}</section>",
        CSS
    )
}
/// Ya contesta. Si antes contestaba otro, se dice, y se puede cambiar.
fn connected_note(db: &Database, key: &str, model: &str, here: &str) -> String {
    let name = esc(name_of(key));
    let first = answers()
        .map(|(first, _)| first)
        .filter(|first| first != key);
    let said = match &first {
        None => format!(
            "<b>La IA está lista.</b> Contesta {name} con el modelo {}.",
            esc(model)
        ),
        Some(first) => format!(
            "<b>{name} está conectado</b> con el modelo {}. De momento sigue contestando {}.",
            esc(model),
            esc(name_of(first))
        ),
    };
    let swap = first.map_or(String::new(), |first| {
        format!(
            "{}<button class=primary name=op value={FIRST}>Que conteste {name}</button><small>{} quedará de reserva: contestará cuando {name} no pueda.</small></form>",
            form(key, here),
            esc(name_of(&first))
        )
    });
    format!(
        "<p class=aidone role=status>{}<span>{said}</span></p>{swap}{}<p><a href='{}'>Conectar otro proveedor</a></p>",
        ui::icon("circle-check"),
        spending(db),
        esc(&step(here, PICK, ""))
    )
}
fn form(key: &str, here: &str) -> String {
    format!(
        "<form method=post action='{HERE}' class=aiform autocomplete=off><input type=hidden name=p value='{}'><input type=hidden name=volver value='{}'>",
        esc(key),
        esc(here)
    )
}
/// Cuánto se lleva gastado y hasta dónde se puede llegar, para quien puede cambiarlo.
pub(super) fn spending(db: &Database) -> String {
    const LIMITS: &str = "/crm/ajustes/control";
    if !ui::allowed(LIMITS) {
        return String::new();
    }
    let s = control::spending(db);
    format!(
        "<p class=aispend>{}<span>Como mucho, <b>{} peticiones al día</b> y <b>{} al mes</b> en proveedores de pago. Hoy van {}, y este mes, {}. <a href='{LIMITS}'>Cambiar los límites</a></span></p>",
        ui::icon("gauge"),
        s.limit,
        web::kept(web::money(s.budget)),
        s.today,
        web::kept(web::money(s.spent)),
    )
}
/// Los proveedores, por lo que le importa a quien elige: si se puede empezar sin pagar y adónde va lo que
/// escribe.
fn choose(here: &str) -> String {
    format!(
        "<h2>¿Quién pone la IA?</h2><p>Con uno basta, y luego puedes cambiar o añadir más. Si solo quieres probar, Groq tiene un plan gratuito. Si quieres que nada salga de tu equipo, Ollama.</p>{}",
        groups(here)
    )
}
fn option(p: &Provider, here: &str) -> String {
    format!(
        "<li><a href='{}'>{}<b>{}</b><small>{}{}</small></a></li>",
        esc(&step(here, &p.clave, "")),
        brand::logo(&p.logo, 36),
        esc(&p.nombre),
        if state(&p.clave).is_some() {
            "Conectado. "
        } else {
            ""
        },
        esc(&p.para)
    )
}
fn groups(here: &str) -> String {
    let group = |title: &str, text: &str, of: &dyn Fn(&Provider) -> bool| {
        let all: Vec<&Provider> = CATALOG.iter().filter(|p| of(p)).collect();
        // Plegar uno solo no ahorra nada.
        let few = if all.len() > FEW + 1 { FEW } else { all.len() };
        let (few, rest) = all.split_at(few);
        let list = |some: &[&Provider]| {
            format!(
                "<ul class=aiopts>{}</ul>",
                some.iter().map(|p| option(p, here)).collect::<String>()
            )
        };
        let rest = if rest.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = rest.iter().map(|p| p.nombre.as_str()).collect();
            format!(
                "<details><summary>Más: {}</summary>{}</details>",
                esc(&names.join(", ")),
                list(rest)
            )
        };
        format!("<h3>{title}</h3><p>{text}</p>{}{rest}", list(few))
    };
    format!(
        "{}{}{}",
        group(
            "Gratis para empezar",
            "En internet, con uso gratuito hasta un límite.",
            &|p| !p.local && !p.gratis.is_empty()
        ),
        group(
            "De pago por uso",
            "En internet. Se paga al proveedor por lo que se usa, aparte de cualquier suscripción.",
            &|p| !p.local && p.gratis.is_empty()
        ),
        group(
            "En tu ordenador",
            "Lo que escribes no sale de tu equipo o de tu red. Hace falta una máquina con bastante memoria.",
            &|p| p.local
        ),
    )
}
/// Los que se pueden añadir, para la página de quien ya sabe lo que quiere.
pub(super) fn others(open: bool) -> String {
    format!(
        "<details class='card aimore'{}><summary>Añadir un proveedor</summary><section class=aicon>{}</section></details>",
        if open { " open" } else { "" },
        groups(HERE)
    )
}
/// Qué ha pasado y qué se hace ahora, dicho para quien no sabe de esto.
fn trouble(p: &Provider, k: Option<&Key>, t: Trouble) -> String {
    let name = esc(&p.nombre);
    let address = esc(k.map_or("", |k| &k.url));
    match t {
        Trouble::Unknown => String::new(),
        Trouble::Key => "Eso no parece una clave. Cópiala entera, sin espacios.".into(),
        Trouble::Address if p.local => "Esa dirección no vale. Escríbela como <code>http://localhost:11434/v1</code>. Con <code>http://</code> solo puede ser la de este equipo o la de otro de tu red.".into(),
        Trouble::Address => format!("Esa dirección no es de {name}. Cópiala de su consola, o déjala vacía."),
        Trouble::Auth if p.local => format!("{name} pide una clave, o no acepta la que has puesto. Pégala abajo."),
        Trouble::Auth => format!(
            "{name} no acepta la clave. Puede estar a medias, borrada o caducada{}. Crea otra y pégala entera.",
            if p.zona.is_empty() { "" } else { ", o ser de otra región" }
        ),
        Trouble::Credit => format!(
            "La clave es buena, pero la cuenta no tiene saldo. <a href='{}' target=_blank rel='noopener noreferrer'>Recárgala en la web de {name}</a> y vuelve a comprobar: no hace falta pegar la clave otra vez.",
            esc(&p.saldo)
        ),
        Trouble::Limit => format!("La clave es buena, pero {name} no admite más peticiones ahora mismo. Espera un minuto y vuelve a comprobar."),
        Trouble::Model => format!("La clave es buena, pero {name} no deja usar ese modelo. Elige otro."),
        Trouble::Choose => "La clave es buena. Solo falta elegir el modelo.".into(),
        Trouble::Empty => format!("{name} contesta, pero no tiene ningún modelo. Descarga uno y vuelve a comprobar."),
        Trouble::Network if p.local => {
            let there = if address.contains("localhost") && crate::ia::direccion::boxed() {
                "El CRM está en un contenedor, y ahí «localhost» es el propio contenedor: escribe <code>host.docker.internal</code> en su lugar."
            } else {
                "Si está en otro equipo, escribe su nombre o su dirección, y revisa que admita conexiones de la red."
            };
            format!("No contesta nadie en <code>{address}</code>. Comprueba que {name} está abierto. {there}")
        }
        Trouble::Network => format!("No se ha podido hablar con {name}. Espera un momento y vuelve a comprobar. Si sigue igual, mira que este equipo tenga internet."),
        Trouble::Format => format!("{name} ha contestado algo que no se entiende.{}", if p.local { " Revisa la dirección: suele acabar en <code>/v1</code>." } else { " Vuelve a comprobar en un momento." }),
        Trouble::Cap => "La clave es buena, pero se ha llegado al límite de peticiones o de gasto. Se cambia en <a href='/crm/ajustes/control'>Alertas y límites</a>.".into(),
        Trouble::Failed => "No se ha podido guardar. Vuelve a intentarlo.".into(),
    }
}
/// El desplegable de modelos: primero los propuestos que la clave puede usar.
fn pick_model(p: &Provider, k: &Key) -> String {
    let first = p.sugeridos.iter().filter(|m| k.models.contains(m));
    let rest = k.models.iter().filter(|m| !p.sugeridos.contains(m));
    let options: String = first
        .chain(rest)
        .map(|m| {
            format!(
                "<option{}>{}</option>",
                if *m == k.model { " selected" } else { "" },
                esc(m)
            )
        })
        .collect();
    format!("<label>Modelo<select name=modelo required>{options}</select></label>")
}
/// Dónde está el servidor, si se puede decir.
pub(super) fn address(p: &Provider, k: Option<&Key>) -> String {
    if !p.asks_address() {
        return String::new();
    }
    let (label, need) = if p.local {
        (
            "Dirección",
            " required placeholder='http://localhost:8000/v1'",
        )
    } else {
        (
            "Dirección de tu espacio de trabajo (solo si usas otra región)",
            "",
        )
    };
    format!(
        "<label>{label}<input name=url inputmode=url maxlength=300 autocapitalize=none spellcheck=false value='{}'{need}></label>",
        esc(&k.map_or_else(|| p.suggested(), |k| k.url.clone()))
    )
}
/// El campo de la clave. La guardada no se enseña nunca: `blank` dice si se puede dejar vacío.
pub(super) fn secret(p: &Provider, blank: bool) -> String {
    format!(
        "<label>{}<span class=wpass><input type=password name=clave maxlength=4096 autocomplete=new-password{}><button type=button class=ghost data-reveal aria-label='Mostrar u ocultar la clave' title='Mostrar u ocultar'>{}</button></span></label>",
        if p.local {
            "Clave (solo si la pide)"
        } else {
            "Clave"
        },
        if blank { "" } else { " required minlength=8" },
        ui::icon("eye")
    )
}
/// Donde puede salir gratis y no se ve desde aquí: si lo es, no gasta presupuesto.
pub(super) fn free(p: &Provider, k: Option<&Key>) -> String {
    if !p.may_be_free() {
        return String::new();
    }
    format!(
        "<label class=wide><input type=checkbox name=gratis value=si{}> {}: no contar gasto</label>",
        if k.is_some_and(|k| k.free) {
            " checked"
        } else {
            ""
        },
        if p.local {
            "Este servidor no cobra por contestar"
        } else {
            "Mi cuenta es gratuita y no puede cobrarme"
        }
    )
}
fn guide(p: &Provider, k: Option<&Key>, wrong: Trouble, here: &str) -> String {
    let steps: String = p
        .ayuda
        .iter()
        .map(|s| format!("<li>{}</li>", linked(s)))
        .collect();
    let notes: String = p
        .avisos
        .iter()
        .map(|s| format!("<li>{}</li>", esc(s)))
        .collect();
    let kept = k.is_some_and(|k| !k.secret.is_empty());
    let told = trouble(p, k, wrong);
    let told = if told.is_empty() {
        String::new()
    } else {
        format!(
            "<p class='aiwrong{}' role=alert>{}<span>{told}</span></p>",
            if wrong == Trouble::Choose {
                " info"
            } else {
                ""
            },
            ui::icon(if wrong == Trouble::Choose {
                "info"
            } else {
                "triangle-alert"
            })
        )
    };
    let form = form(&p.clave, here);
    let model = k
        .filter(|k| !k.models.is_empty() && matches!(wrong, Trouble::Model | Trouble::Choose))
        .map_or(String::new(), |k| pick_model(p, k));
    let gratis = if wrong == Trouble::Credit && !p.gratis_modelo.is_empty() {
        format!(
            "{form}<input type=hidden name=modelo value='{}'><button data-busy='Comprobando…'>Usar un modelo gratuito</button></form>",
            esc(&p.gratis_modelo)
        )
    } else {
        String::new()
    };
    format!(
        "<p><a href='{}'>← Elegir otro</a></p><header>{}<div><h2>Conectar {}</h2><p>{}</p></div></header>{told}{gratis}<ol class=aisteps>{steps}<li>{}{form}{}{}{}{model}<button class=primary data-busy='Comprobando…'>Comprobar</button></form><small>{}</small></li></ol>{}<h3>Antes de darle datos de clientes</h3><ul class=ainotes>{notes}</ul>",
        esc(&step(here, PICK, "")),
        brand::logo(&p.logo, 40),
        esc(&p.nombre),
        esc(&p.para),
        if p.local {
            "Comprueba que contesta:"
        } else if kept {
            "La clave ya está guardada. Déjala vacía para usar la misma:"
        } else {
            "Pégala aquí y comprueba que funciona:"
        },
        address(p, k),
        secret(p, kept || p.local),
        free(p, k),
        if p.local {
            "Para comprobarlo se le hace una pregunta de una palabra. La primera vez puede tardar un minuto."
        } else {
            "Se guarda cifrada y no se vuelve a enseñar. Para comprobarla se le hace una pregunta de una palabra."
        },
        if p.gratis.is_empty() {
            String::new()
        } else {
            format!("<p class=aifree><b>Lo gratuito.</b> {}</p>", esc(&p.gratis))
        }
    )
}
/// La pantalla suelta, desde Ajustes.
pub async fn start(
    State(db): State<Db>,
    Query(q): Query<BTreeMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(M::Agentes, A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Html(web::settings_page(&format!(
        "{}<article class=card>{}</article><script>{}</script>",
        ui::header(
            "Ajustes",
            "Conectar la IA",
            "Paso a paso. No hace falta saber de esto.",
            &format!("<a class=btn href='{PAGE}'>Proveedores de IA</a>")
        ),
        crate::ia::connect_block(&db, HERE, &q),
        integraciones::SCRIPT,
    ))))
}
pub async fn attempt(
    State(db): State<Db>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Redirect, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let f = org::Fields(pairs);
    let p = provider(f.get("p")).ok_or(StatusCode::BAD_REQUEST)?;
    let wrong = if f.get("op") == FIRST {
        lead(&p.clave).err().map(|_| Trouble::Failed)
    } else {
        connect(&db, p, &f).await.err()
    };
    Ok(Redirect::to(&step(
        ui::safe(f.get("volver")),
        &p.clave,
        wrong.unwrap_or_default().text(),
    )))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enlaces_del_catalogo() {
        assert_eq!(
            linked("Abre [Claves](https://a.example/k?x=1&y=2) y <crea>."),
            "Abre <a href='https://a.example/k?x=1&amp;y=2' target=_blank rel='noopener noreferrer'>Claves</a> y &lt;crea&gt;."
        );
        assert_eq!(
            linked("Uno [malo](javascript:x)"),
            "Uno [malo](javascript:x)"
        );
        for p in CATALOG.iter() {
            for s in &p.ayuda {
                assert!(!linked(s).contains("]("), "{}: {s}", p.clave);
            }
        }
    }
    #[test]
    fn se_vuelve_a_la_misma_pagina() {
        assert_eq!(
            step("/crm/estreno?paso=ia", "groq", "saldo"),
            "/crm/estreno?paso=ia&ia=groq&ia_falta=saldo#conectar-ia"
        );
        assert_eq!(step("/crm/x", "groq", ""), "/crm/x?ia=groq#conectar-ia");
    }
    #[test]
    fn cada_fallo_dice_que_hacer_y_no_ensena_la_clave() {
        let k = Key {
            secret: "clave-CENTINELA".into(),
            url: "http://localhost:11434/v1".into(),
            models: vec!["uno".into()],
            ..Default::default()
        };
        for p in CATALOG.iter() {
            for t in Trouble::ALL {
                let html = guide(p, Some(&k), *t, HERE);
                assert!(html.contains("role=alert") && !html.contains("CENTINELA"));
            }
            assert!(!guide(p, None, Trouble::Unknown, HERE).contains("role=alert"));
        }
    }
}
