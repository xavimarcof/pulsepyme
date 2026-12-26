//! El orden de los proveedores: quién contesta ahora, quién está en pausa y hasta cuándo, y las
//! reservas.
use super::*;
use dashboard::control::Room;

const LIMITS: &str = "<a class=und href='/crm/ajustes/control'>Alertas y límites</a>";

/// Una etiqueta: su tono y su texto.
type Label = (&'static str, &'static str);

pub(super) fn tone(p: &Pause) -> Label {
    let tone = match p.state {
        KeyState::Auth | KeyState::Model => "danger dot",
        _ => "warn dot",
    };
    (tone, p.label())
}
/// «hoy a las 11:04», «mañana a las 9:00» o la fecha entera.
fn soon(t: i64) -> String {
    let Some(at) = chrono::DateTime::from_timestamp(t, 0) else {
        return String::new();
    };
    let at = at.with_timezone(&chrono::Local);
    let days = at
        .date_naive()
        .signed_duration_since(chrono::Local::now().date_naive())
        .num_days();
    match days {
        0 => format!("hoy a las {}", at.format("%H:%M")),
        1 => format!("mañana a las {}", at.format("%H:%M")),
        _ => format!("el {}", dates::said(t)),
    }
}
/// Hasta cuándo está en pausa y qué hay que mirar.
pub(super) fn why(p: &Pause) -> String {
    let what = match p.state {
        KeyState::Auth => "El proveedor no acepta la clave: revísala. ",
        KeyState::Model => "No reconoce el modelo pedido: revísalo. ",
        _ => "",
    };
    let until = if p.until > p.since {
        format!("Dice que vuelve {}. ", soon(p.until))
    } else {
        String::new()
    };
    // Si ya va a esperar hasta entonces, no hay otra hora que contar.
    let retry = if p.until > p.since && p.until <= p.retry {
        String::new()
    } else {
        format!("Se le vuelve a preguntar {}.", soon(p.retry))
    };
    format!("{what}{until}{retry}").trim_end().to_owned()
}
/// Quitarle la pausa, para quien acaba de recargarlo o no quiere esperar.
pub(super) fn release(key: &str) -> String {
    format!(
        "<form method=post action='{PAGE}' class=inline><input type=hidden name=p value='{}'><button class=sm name=op value={}>{}Volver a preguntarle</button></form>",
        esc(key),
        IaOp::Release,
        ui::icon("refresh-cw")
    )
}
/// Cómo está un proveedor: la etiqueta y, si hace falta, qué significa.
fn describe(s: &Standing) -> (Label, String) {
    match s {
        Standing::Ready => (("", "Disponible"), String::new()),
        Standing::Paused(p) => (tone(p), why(p)),
        Standing::Due(p) => (
            ("info dot", "Por comprobar"),
            format!(
                "Dijo que volvía {}. La próxima petición comprueba si ya contesta.",
                soon(p.until)
            ),
        ),
        Standing::NoModel => (
            ("warn dot", "Falta el modelo"),
            "No se le puede preguntar hasta que elijas su modelo, aquí o en su tarjeta.".into(),
        ),
    }
}
fn place(n: usize) -> String {
    match n {
        0 => "Principal".into(),
        n => format!("{n}.ª reserva"),
    }
}
/// Lo que se ofrece en un desplegable de proveedores: los conectados.
fn options(current: &str) -> String {
    connected()
        .into_iter()
        .map(|(k, n)| {
            format!(
                "<option value='{}'{}>{}</option>",
                esc(&k),
                if k == current { " selected" } else { "" },
                esc(&n)
            )
        })
        .collect()
}
/// Los proveedores de la empresa, por orden, y cómo está cada uno.
struct Line<'a> {
    pick: &'a Pick,
    standing: Standing,
    /// Es de pago y se ha llegado al gasto máximo del mes.
    over: bool,
}
impl Line<'_> {
    /// Por qué no contesta, dentro de una frase.
    fn excuse(&self) -> String {
        match &self.standing {
            Standing::Paused(p) | Standing::Due(p) => p.explain(),
            Standing::NoModel => "falta elegir su modelo".into(),
            Standing::Ready if self.over => "sin presupuesto este mes".into(),
            Standing::Ready => String::new(),
        }
    }
}
/// La frase de arriba: quién contesta ahora y por qué.
fn lead(lines: &[Line], next: Option<usize>, room: Room) -> String {
    let name = |i: usize| esc(name_of(&lines[i].pick.provider));
    if lines.is_empty() {
        return "Todavía no hay ningún proveedor conectado: la IA no contesta. Conecta uno más abajo.".into();
    }
    if room == Room::Day {
        return format!(
            "La IA no contesta hasta mañana: se ha llegado al máximo de peticiones de hoy. Se cambia en {LIMITS}."
        );
    }
    if next.is_none() && lines.iter().any(|l| l.over) {
        return format!(
            "La IA no contesta: otra petición pasaría del gasto máximo de este mes. Se cambia en {LIMITS}."
        );
    }
    if let ([only], None) = (lines, next) {
        return format!(
            "Contesta solo <b>{}</b> y ahora no puede: {}. Si pones otros detrás, contestará el siguiente.",
            name(0),
            only.excuse()
        );
    }
    let Some(i) = next else {
        return "Ahora no puede contestar ninguno. La IA volverá en cuanto lo haga el primero."
            .into();
    };
    if let Standing::Due(p) = &lines[i].standing {
        return format!(
            "La próxima petición prueba con <b>{}</b>, que estaba {}. Si sigue igual, pasa al siguiente.",
            name(i),
            p.explain()
        );
    }
    let instead = if i == 0 {
        ", el principal".to_owned()
    } else {
        format!(" en lugar de {} ({})", name(0), lines[0].excuse())
    };
    let after = if lines.len() == 1 {
        " No tiene reservas: si se queda sin cuota, no contesta nadie."
    } else if i == 0 {
        " Si no puede, contesta el siguiente."
    } else {
        " Se volverá al principal en cuanto pueda."
    };
    format!("Ahora contesta <b>{}</b>{instead}.{after}", name(i))
}
fn row(n: usize, line: &Line, next: Option<usize>, edit: bool) -> String {
    let key = &line.pick.provider;
    let (mut label, detail) = describe(&line.standing);
    if matches!(line.standing, Standing::Ready) {
        label = match next {
            Some(i) if i == n => ("ok dot", "Contesta ahora"),
            _ if line.over => ("warn dot", "Sin presupuesto"),
            Some(_) => ("", "En reserva"),
            None => label,
        }
    }
    let model = if line.pick.model.is_empty() {
        String::new()
    } else {
        format!(" · {}", esc(&line.pick.model))
    };
    format!(
        "<li{}>{}<div><b>{}</b><small>{}{model}</small></div><div class=istate>{}{}{}</div></li>",
        if next == Some(n) { " class=now" } else { "" },
        brand::logo(logo_of(key), 28),
        esc(name_of(key)),
        place(n),
        ui::badge(label.0, label.1),
        if detail.is_empty() {
            String::new()
        } else {
            format!("<small>{detail}</small>")
        },
        if edit && matches!(line.standing, Standing::Paused(_)) {
            release(key)
        } else {
            String::new()
        }
    )
}
/// El formulario: seis puestos, los vacíos no cuentan.
fn form(d: &Data) -> String {
    if d.keys.is_empty() {
        return String::new();
    }
    let list = &d.order;
    let places: String = (0..PLACES)
        .map(|n| {
            let current = list.get(n).map_or("", |p| p.provider.as_str());
            let pick = list.get(n).cloned().unwrap_or_default();
            let (name, title) = (format!("m{}", n + 1), place(n));
            let model = match provider(&pick.provider).zip(d.keys.get(&pick.provider)) {
                Some((p, k)) => models(p, Some(k), &name, &pick.model, "Modelo predeterminado"),
                None => format!(
                    "<input name={name} maxlength=160 value='{}' placeholder='Modelo predeterminado' autocapitalize=none spellcheck=false>",
                    esc(&pick.model)
                ),
            };
            format!(
                "<li><b>{title}</b><label><span class=sr>{title}: proveedor</span><select name=p{}><option value=''>Ninguno</option>{}</select></label><label><span class=sr>{title}: modelo</span>{model}</label></li>",
                n + 1,
                options(current)
            )
        })
        .collect();
    format!(
        "<details><summary>{}</summary><form method=post action='{PAGE}' class=wform><ol class=iplaces><li class=head aria-hidden=true><span></span><span>Proveedor</span><span>Modelo (opcional)</span></li>{places}</ol><p class=mhint>Sin modelo se usa el predeterminado. Escríbelo como lo llama el proveedor.</p><div class=wacts><button class=primary name=op value={}>Guardar el orden</button></div></form></details>",
        if list.len() < 2 {
            "Poner proveedores de reserva"
        } else {
            "Cambiar el orden"
        },
        IaOp::Order
    )
}
/// Lo que hay que saber antes de poner a un proveedor en la lista.
fn notes() -> String {
    let note = |glyph: &str, text: &str| format!("<li>{}<span>{text}</span></li>", ui::icon(glyph));
    let paid = format!(
        "Los de pago dejan de contestar al llegar al gasto máximo del mes, que está en {LIMITS}. Los gratuitos y los de tu ordenador no gastan."
    );
    let mail = if mail::ready() && mail::settings().ai {
        note(
            "mail",
            "Si cambian los proveedores de la lista, la IA sobre el correo se para hasta que se vuelva a autorizar en <a class=und href='/crm/ajustes/correo'>Correo</a>.",
        )
    } else {
        String::new()
    };
    format!(
        "<ul class='inotes mhint'>{}{}{mail}</ul>",
        note("euro", &paid),
        note(
            "send",
            "Lo que se pregunta llega al que contesta y a los que se ha intentado antes."
        ),
    )
}
pub(super) fn section(d: &Data, room: Room, now: i64, edit: bool) -> String {
    let list = &d.order;
    let lines: Vec<Line> = list
        .iter()
        .map(|pick| Line {
            pick,
            standing: d.standing(pick, now),
            over: room == Room::Budget && !d.free(pick),
        })
        .collect();
    let next = d
        .next(list, room, now)
        .and_then(|p| list.iter().position(|x| x == p));
    let rows: String = lines
        .iter()
        .enumerate()
        .map(|(n, l)| row(n, l, next, edit))
        .collect();
    let log: String = d
        .log
        .iter()
        .map(|(t, text)| {
            format!(
                "<li><time>{}</time><span>{}</span></li>",
                when(*t),
                esc(text)
            )
        })
        .collect();
    format!(
        "<article class=card id=orden><h2>Orden de los proveedores</h2><p>{}</p>{}{}{}{}</article>",
        lead(&lines, next, room),
        if rows.is_empty() {
            String::new()
        } else {
            format!("<ol class=iorder>{rows}</ol>")
        },
        notes(),
        if edit { form(d) } else { String::new() },
        if log.is_empty() {
            String::new()
        } else {
            format!(
                "<details><summary>Últimos relevos</summary><ul class=ilog>{log}</ul></details>"
            )
        }
    )
}
/// Qué proveedor usa cada función.
pub(super) fn uses(d: &Data, room: Room, now: i64, edit: bool) -> String {
    let line = |(u, key, label, hint): &(Use, &str, &str, &str)| {
        let own = d.own(*u);
        let chain = d.chain(own.clone());
        let live = d.next(&chain, room, now).or(chain.first());
        let live = live.map(|p| p.provider.as_str());
        let model = own.as_ref().map_or("", |p| p.model.as_str());
        let field = own.as_ref().map_or("", |p| p.provider.as_str());
        // Los agentes tienen el suyo: aquí solo se decide el que se propone al crear uno.
        let agents = *u == Use::Agents;
        let first = chain.first().map(|p| p.provider.as_str());
        let relief = match first.zip(live) {
            Some((first, live)) if !agents && first != live => format!(
                "<small class=inow>Ahora contesta {} en lugar de {}.</small>",
                esc(name_of(live)),
                esc(name_of(first))
            ),
            _ => String::new(),
        };
        let behind = own.as_ref().map_or(String::new(), |p| {
            let name = esc(name_of(&p.provider));
            if chain.len() == 1 {
                format!(
                    "<small>Si {name} no puede, no contesta nadie: no hay otro en la lista.</small>"
                )
            } else {
                format!("<small>Detrás de {name} va la lista de la empresa.</small>")
            }
        });
        let logo = if agents { first } else { live }.map_or_else(
            || ui::icon("sparkles").to_string(),
            |key| brand::logo(logo_of(key), 28),
        );
        let choice = if edit {
            format!(
                "<label>Proveedor<select name='u.{key}'><option value=''>La lista de la empresa</option>{}</select></label><label>Modelo<input name='m.{key}' maxlength=160 value='{}' placeholder='El predeterminado' autocapitalize=none spellcheck=false></label>",
                options(field),
                esc(model)
            )
        } else {
            format!(
                "<span>{}</span><span>{}</span>",
                own.as_ref()
                    .map_or("La lista de la empresa".into(), |p| esc(name_of(
                        &p.provider
                    ))),
                if model.is_empty() {
                    "Modelo predeterminado".into()
                } else {
                    esc(model)
                }
            )
        };
        format!(
            "<li>{logo}<div><b>{label}</b><small>{hint}</small>{behind}{relief}</div>{choice}</li>"
        )
    };
    USES.iter().map(line).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pause(state: KeyState, until: i64, retry: i64) -> Pause {
        Pause {
            state,
            since: Utc::now().timestamp() - 60,
            until,
            retry,
            ..Default::default()
        }
    }
    #[test]
    fn la_pausa_se_explica_sin_repetir_la_hora() {
        let now = Utc::now().timestamp();
        let (week, six) = (now + 7 * 86400, now + 6 * 3600);
        let t = why(&pause(KeyState::Limit, week, six));
        assert!(t.contains("Dice que vuelve el ") && t.contains("Se le vuelve a preguntar "));
        let t = why(&pause(KeyState::Limit, six, six));
        assert!(t.contains("Dice que vuelve ") && !t.contains("volver a preguntar"));
        assert!(!t.contains("Se le vuelve"));
        let t = why(&pause(KeyState::Credit, 0, six));
        assert!(t.starts_with("Se le vuelve a preguntar "));
        assert!(why(&pause(KeyState::Auth, 0, six)).contains("clave"));
    }
}
