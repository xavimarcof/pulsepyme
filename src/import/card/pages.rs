//! Bloques de la ficha del contacto: sus datos ampliados y sus oportunidades.
use super::*;
use web::{esc, start};

/// Bloques de la ficha del contacto con los datos ampliados y sus oportunidades.
pub fn ficha(c: &Contact) -> String {
    let see = See {
        fiscal: team::shows(perms::Field::Fiscal),
        private: team::shows(perms::Field::Notas),
    };
    let frozen = team::preview();
    let mut s = format!(
        "<article><h2>Datos fiscales y de la ficha</h2>{}",
        facts(&c.profile, &see)
    );
    if team::card(perms::A::Editar, c) && !frozen {
        s += &editor(c, &see)
    }
    s += "</article>";
    if team::on(perms::M::Oportunidades, perms::A::Ver, c) {
        s += &deals(c, &see, frozen)
    }
    s
}
/// Datos de la ficha que solo ven algunos perfiles.
struct See {
    fiscal: bool,
    /// Observaciones, de la ficha y de sus oportunidades.
    private: bool,
}
/// Une los textos que no estén vacíos.
fn join(parts: &[&str], with: &str) -> String {
    parts
        .iter()
        .filter(|v| !v.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(with)
}
/// Contenido si hay dato; si no, nada.
fn some(v: &str, html: impl FnOnce(&str) -> String) -> String {
    if v.is_empty() { String::new() } else { html(v) }
}
/// Datos de la ficha con valor. Los campos vacíos no se enseñan.
fn facts(p: &Profile, see: &See) -> String {
    let mut rows = String::new();
    let mut row = |label: &str, html: String| {
        if !html.is_empty() {
            rows += &format!("<dt>{label}<dd>{html}")
        }
    };
    if see.fiscal {
        let place = join(&[&p.zip, &p.city], " ");
        let address = join(&[&p.address, &place, &p.region, &p.country], ", ");
        row("NIF/CIF", esc(&p.tax));
        row("Dirección", esc(&address));
    }
    row(
        "Página web",
        some(&p.site, |v| {
            format!(
                "<a href='{0}' rel='noopener noreferrer' target=_blank>{0}</a>",
                esc(v)
            )
        }),
    );
    row("Persona de contacto", esc(&p.person));
    row(
        "Teléfono 2",
        some(&p.phone2, |v| {
            format!("<a href='tel:{}'>{}</a>", esc(&v.replace(' ', "")), esc(v))
        }),
    );
    row("Origen", esc(&p.source));
    row(
        "Etiquetas",
        p.tags
            .iter()
            .map(|t| ui::badge("", &esc(t)))
            .collect::<Vec<_>>()
            .join(" "),
    );
    row("Cliente desde", some(&p.since, ui::date));
    row("ID externo", esc(&p.ext));
    if see.private {
        row("Observaciones", esc(&p.notes).replace('\n', "<br>"));
    }
    if rows.is_empty() {
        "<p>Sin datos fiscales ni dirección todavía.</p>".to_owned()
    } else {
        format!("<dl class=kv>{rows}</dl>")
    }
}
/// Formulario de la ficha. Los campos que la persona no ve tampoco se le ofrecen para editar:
/// el servidor conserva su valor.
fn editor(c: &Contact, see: &See) -> String {
    let p = &c.profile;
    let (mut tax, mut place, mut notes) = (String::new(), String::new(), String::new());
    if see.fiscal {
        tax = format!(
            r#"<label>NIF/CIF<input name=tax maxlength=20 value="{}"></label>"#,
            esc(&p.tax)
        );
        place = format!(
            r#"<label class=wide>Dirección<input name=address maxlength=200 value="{}"></label><label>Código postal<input name=zip maxlength=12 value="{}"></label><label>Ciudad<input name=city maxlength=80 value="{}"></label><label>Provincia<input name=region maxlength=80 value="{}"></label><label>País<input name=country maxlength=60 value="{}"></label>"#,
            esc(&p.address),
            esc(&p.zip),
            esc(&p.city),
            esc(&p.region),
            esc(&p.country)
        );
    }
    if see.private {
        notes = format!(
            "<label class=wide>Observaciones<textarea name=notes rows=3 maxlength=4000>{}</textarea></label>",
            esc(&p.notes)
        );
    }
    format!(
        r#"<details><summary>Editar datos de la ficha</summary>{}{tax}<label>Persona de contacto<input name=person maxlength=120 value="{}"></label>{place}<label>Página web<input name=site maxlength=200 value="{}"></label><label>Teléfono 2<input name=phone2 type=tel value="{}"></label><label>Origen<input name=source maxlength=80 value="{}"></label><label>Etiquetas<input name=tags value="{}"><small>Separadas por comas.</small></label>{notes}<button class=primary>Guardar datos</button></form></details>"#,
        web::edits(c, Op::Profile),
        esc(&p.person),
        esc(&p.site),
        esc(&p.phone2),
        esc(&p.source),
        esc(&p.tags.join(", ")),
    )
}
/// Oportunidades de la ficha, con lo que la persona puede hacer con ellas.
fn deals(c: &Contact, see: &See, frozen: bool) -> String {
    let may = |a: perms::A| team::on(perms::M::Oportunidades, a, c) && !frozen;
    let amounts = team::priced(perms::M::Oportunidades, c);
    let mut s = format!(
        "<article><div class=cardhead><h2>Oportunidades</h2>{}</div>",
        ui::badge("", &c.deals.len().to_string())
    );
    if c.deals.is_empty() {
        s += "<p>No hay oportunidades registradas para este contacto.</p>"
    }
    let edit = may(perms::A::Editar);
    for d in &c.deals {
        s += &deal(d, amounts, see);
        if edit {
            s += &mark_as(c.id, d)
        }
    }
    if may(perms::A::Crear) {
        s += &format!(
            "<details><summary>Nueva oportunidad</summary>{}<label class=wide>Nombre de la oportunidad<input name=text required maxlength=140></label><label>Importe estimado (€)<input name=price inputmode=decimal placeholder='0,00'></label><label>Probabilidad %<input name=rate type=number min=0 max=100 value=50></label><label>Cierre previsto<input type=date name=date></label><button class=primary>Añadir oportunidad</button></form></details>",
            start(c.id, Op::Deal),
        );
    }
    s + "</article>"
}
fn deal(d: &Deal, amounts: bool, see: &See) -> String {
    let tone = match d.status {
        DealStatus::Won => "ok",
        DealStatus::Lost => "bad",
        DealStatus::Open | DealStatus::Other(_) => "info",
    };
    let mut facts: Vec<String> = Vec::new();
    if d.prob > 0 {
        facts.push(format!("{} % de probabilidad", d.prob))
    }
    if !d.close.is_empty() {
        facts.push(format!("cierre previsto {}", ui::date(&d.close)))
    }
    if !d.owner.is_empty() {
        facts.push(esc(&org::name_of(&d.owner)))
    }
    format!(
        "<div class=row><div><b>{}</b><small>{}</small></div>{}<b class=num>{}</b></div>{}",
        esc(&d.name),
        facts.join(" · "),
        ui::badge(tone, &esc(d.status.text())),
        if amounts {
            web::amount(d.amount)
        } else {
            "—".into()
        },
        some(if see.private { &d.notes } else { "" }, |v| {
            format!("<small>{}</small>", esc(v))
        }),
    )
}
/// Formulario para cambiar el estado de una oportunidad.
fn mark_as(card: u64, d: &Deal) -> String {
    let options: String = DealStatus::ALL
        .iter()
        .filter(|st| **st != d.status)
        .map(|st| format!("<option>{st}</option>"))
        .collect();
    format!(
        "{}<input type=hidden name=product value={}><select aria-label='Estado de la oportunidad {}' name=status required><option value=''>Marcar como…</option>{options}</select><button>Actualizar</button></form>",
        start(card, Op::DealStatus),
        d.id,
        esc(&d.name),
    )
}
