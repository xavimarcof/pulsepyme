//! Una fila del archivo: su tarjeta en la lista de revisión y la página para verla y corregirla.
use super::*;

fn status_badge(s: Outcome) -> String {
    match s {
        Outcome::New => ui::badge("ok", "Nuevo"),
        Outcome::Updated => ui::badge("info", "Se actualizará"),
        Outcome::Duplicate => ui::badge("", "Duplicado · se omite"),
        Outcome::Undecided => ui::badge("warn", "Por decidir"),
        Outcome::Failed => ui::badge("danger", "Con errores"),
        Outcome::Excluded => ui::badge("", "Excluida"),
        Outcome::Ignored | Outcome::Other(_) => ui::badge("", "No se importa"),
    }
}
/// Comparación entre lo que hay en el CRM y lo que trae el archivo.
fn compare(dup: &analysis::Dup) -> String {
    if dup.diffs.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "<div class=cmp role=table aria-label='Comparación de valores'><div role=row class=cmph><span role=columnheader>Campo</span><span role=columnheader>Ahora en el CRM</span><span role=columnheader>En el archivo</span><span role=columnheader>Resultado</span></div>",
    );
    for (label, cur, new, apply) in &dup.diffs {
        s += &format!(
            "<div role=row{}><span role=cell>{}</span><span role=cell data-l='Ahora en el CRM'>{}</span><span role=cell data-l='En el archivo'>{}</span><span role=cell>{}</span></div>",
            if *apply { " class=chg" } else { "" },
            esc(label),
            if cur.is_empty() {
                "<i>vacío</i>".to_owned()
            } else {
                esc(cur)
            },
            if new.is_empty() {
                "<i>vacío</i>".to_owned()
            } else {
                esc(new)
            },
            match (*apply, cur.is_empty(), new.is_empty()) {
                (false, ..) => ui::badge("", "Se conserva"),
                (true, _, true) => ui::badge("warn", "Se vaciará"),
                (true, true, false) => ui::badge("ok", "Se completará"),
                (true, false, false) => ui::badge("info", "Se cambiará"),
            },
        )
    }
    s + "</div>"
}
/// Con qué coincide la fila y, si no es seguro, en qué no.
fn matched(dup: &analysis::Dup) -> String {
    let mut s = format!(
        "Coincide con <b>{}</b> por {}.",
        esc(&dup.label),
        esc(&dup.reason())
    );
    if dup.weak {
        s += " No es una coincidencia segura: decide tú qué hacer."
    }
    s
}
/// Qué pasará con cada opción, si la fila solo coincide en el ID externo. La casilla se aconseja si lo resuelve.
fn outcomes(kind: Kind, r: &Review, dup: &analysis::Dup) -> String {
    if !dup.code {
        return String::new();
    }
    let mut s = String::from(
        "<p class=fine>Puede ser otro registro, si ese identificador es el código de una serie, un cliente o una familia, o el mismo con datos corregidos.",
    );
    for a in &r.can {
        s += match a {
            Action::Create => {
                " Si creas uno independiente, la fila entra como nueva, sin ese identificador, y el que ya está no cambia."
            }
            Action::Fill => " Si completas, el que ya está recibe solo los datos que tenga vacíos.",
            Action::Update if kind == Kind::Deals => {
                " Si actualizas, la que ya está toma los datos de esta fila en los campos marcados en las opciones, pero sigue siendo de su cliente."
            }
            Action::Update => {
                " Si actualizas, el que ya está toma los datos de esta fila en los campos marcados en las opciones."
            }
            Action::Skip => " Si omites, la fila no se importa.",
            Action::Review => "",
        }
    }
    if dup.settles {
        s += " Si en tu archivo cada registro tiene el suyo, siempre el mismo, marca «Cada registro tiene su propio ID externo» en las opciones y no hará falta decidirlo. No lo hagas si es el número de línea."
    }
    s + "</p>"
}
fn field_label(kind: Kind, key: &str) -> &'static str {
    fields::field(kind, key).map_or("Dato", |f| f.label)
}
/// Principio de los formularios de una fila: a cuál se refieren y a qué página se vuelve.
fn row_form(d: &Draft, n: u32, back: &str, class: &str) -> String {
    format!(
        "<form method=post action='{BASE}/i/{}/revisar' class={class}><input type=hidden name=n value={n}><input type=hidden name=volver value='{}'>",
        d.id,
        esc(back)
    )
}
/// Tarjeta de una fila en la lista de revisión.
pub(super) fn card(d: &Draft, r: &Review, back: &str) -> String {
    let mut s = format!(
        "<div class='rv s{}' id=f{}><div class=rvh>{}<b>Fila {}</b><span>{}</span></div>",
        r.s,
        r.n,
        status_badge(r.s),
        r.n,
        esc(&r.label)
    );
    for i in &r.issues {
        s += &format!(
            "<p class={}>{}{}</p>",
            if i.e { "bad" } else { "hint" },
            ui::icon(if i.e { "circle-alert" } else { "info" }),
            esc(&i.m)
        )
    }
    if let Some(dup) = &r.dup {
        s += &format!(
            "<p class=hint>{}<span>{}</span></p>{}{}",
            ui::icon("copy"),
            matched(dup),
            outcomes(d.kind, r, dup),
            compare(dup),
        );
        if r.can.len() > 1 || r.s == Outcome::Undecided && !r.can.is_empty() {
            s += &decision(d, r, back)
        }
    }
    // Página con todos los datos de la fila, que después vuelve aquí.
    let all = format!(
        "{BASE}/i/{}/fila/{}?volver={}",
        d.id,
        r.n,
        esc(&back.replace('&', "%26").replace('?', "%3F"))
    );
    s += &if r.s == Outcome::Failed {
        correction(d, r, back, &all)
    } else {
        format!(
            "{}<a class='btn ghost sm' href='{all}'>{}Ver y corregir</a>{}</form>",
            row_form(d, r.n, back, "'inline quietrow'"),
            ui::icon("pencil"),
            match r.s {
                Outcome::Excluded => format!(
                    "<button class=sm name=op value={}>Volver a incluir</button>",
                    ReviewOp::Include
                ),
                Outcome::Ignored => String::new(),
                _ => format!(
                    "<button class='sm ghost' name=op value={}>Excluir</button>",
                    ReviewOp::Exclude
                ),
            }
        )
    };
    s + "</div>"
}
/// Formulario para decidir qué hacer con una fila que coincide con un registro.
fn decision(d: &Draft, r: &Review, back: &str) -> String {
    let mut form = row_form(d, r.n, back, "inline")
        + &format!(
            "<input type=hidden name=op value={}><label>Qué hacer con esta fila<select name=act>",
            ReviewOp::Decide
        );
    for a in &r.can {
        form += &option(a.slug(), a.label(), *a == r.act)
    }
    if r.s == Outcome::Undecided {
        form += &option("", "— Elige una opción —", true)
    }
    form + "</select></label><button>Aplicar</button></form>"
}
/// Formulario para corregir los primeros campos con errores de una fila, o excluirla.
fn correction(d: &Draft, r: &Review, back: &str, all: &str) -> String {
    let mut wrong: Vec<&str> = r
        .issues
        .iter()
        .filter(|i| i.e && !i.f.is_empty())
        .map(|i| i.f.as_str())
        .collect();
    wrong.dedup();
    let mut form = row_form(d, r.n, back, "inline")
        + &format!("<input type=hidden name=op value={}>", ReviewOp::Correct);
    for key in wrong.iter().take(3) {
        let value = r
            .vals
            .iter()
            .find(|v| v.0 == *key)
            .map_or("", |v| v.1.as_str());
        form += &format!(
            "<label>{}<input name='f_{key}' value='{1}' maxlength={MAX_CELL}><input type=hidden name='o_{key}' value='{1}'></label>",
            field_label(d.kind, key),
            esc(value)
        )
    }
    if !wrong.is_empty() {
        form += "<button class=primary>Guardar corrección</button>"
    }
    form + &format!(
        "<button name=op value={} formnovalidate>Excluir esta fila</button><a class='btn ghost' href='{all}'>Ver todos los datos</a></form><p class=fine>Puedes corregirlo ahora o excluir esta fila. El archivo original no se modifica.</p>",
        ReviewOp::Exclude
    )
}
pub async fn row_page(Path((id, n)): Path<(String, u32)>, Query(v): Query<View>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    with(&id, |d| {
        let base = format!("{BASE}/i/{}", d.id);
        if settle(d) {
            return Redirect::to(&format!("{base}/progreso")).into_response();
        }
        let back = safe_back(d, &v.volver);
        let path = d.dir.join(format!("revision-{}.jsonl", d.ready));
        let Some(r) = analysis::row(&path, n).ok().flatten() else {
            return Redirect::to(&back).into_response();
        };
        let kind = d.kind;
        let mut form = format!(
            "<form method=post action='{base}/revisar'><input type=hidden name=op value={}><input type=hidden name=n value={n}><input type=hidden name=volver value='{}'>",
            ReviewOp::Correct,
            esc(&back)
        );
        for f in fields::fields(kind) {
            let issue: Vec<&analysis::Issue> = r.issues.iter().filter(|i| i.f == f.key).collect();
            // Un dato que falta se puede escribir aunque el archivo no traiga su columna.
            let written = d.fixes.contains_key(&(n, f.key.to_owned()));
            if issue.is_empty() && !written && !d.mapping.contains(&Some(f.key)) {
                continue;
            }
            let value = r.vals.iter().find(|v| v.0 == f.key).map_or("", |v| v.1.as_str());
            let wrong = issue.iter().any(|i| i.e);
            form += &format!(
                "<label{}>{}{}<input name='f_{}' value='{}' maxlength={MAX_CELL}{}><input type=hidden name='o_{}' value='{}'>{}</label>",
                if matches!(f.ty, Ty::Long) { " class=wide" } else { "" },
                f.label,
                if f.required { " *" } else { "" },
                f.key,
                esc(value),
                if wrong { " aria-invalid=true" } else { "" },
                f.key,
                esc(value),
                issue.iter().map(|i| format!("<small class={}>{}</small>", if i.e { "bad" } else { "hint" }, esc(&i.m))).collect::<String>(),
            )
        }
        form += &format!(
            "<div class=acts><button class=primary>Guardar y volver a comprobar</button>{}<a class=btn href='{}'>Volver sin cambios</a></div></form>",
            match r.s {
                Outcome::Excluded => format!("<button name=op value={} formnovalidate>Volver a incluir la fila</button>", ReviewOp::Include),
                Outcome::Ignored => String::new(),
                _ => format!("<button name=op value={} formnovalidate>Excluir esta fila</button>", ReviewOp::Exclude),
            },
            esc(&back)
        );
        let general: String = r.issues.iter().filter(|i| i.f.is_empty()).map(|i| format!("<p class={}>{}{}</p>", if i.e { "bad" } else { "hint" }, ui::icon("info"), esc(&i.m))).collect();
        let dup = r.dup.as_ref().map_or(String::new(), |dup| {
            format!("<article><h2>Coincidencia en el CRM</h2><p>{}</p>{}{}</article>", matched(dup), outcomes(kind, &r, dup), compare(dup))
        });
        let body = format!(
            "<article class=rvlist><div class=rvh>{}<b>Fila {n}</b><span>{}</span></div>{general}<p>Cambia aquí los valores de esta fila. El archivo original no se modifica: la corrección solo se aplica a esta importación.</p>{form}</article>{dup}",
            status_badge(r.s),
            esc(&r.label)
        );
        frame(d, 5, &format!("Fila {n}"), "Corrige los datos de esta fila o exclúyela.", &body).into_response()
    })
    .unwrap_or_else(gone)
}
