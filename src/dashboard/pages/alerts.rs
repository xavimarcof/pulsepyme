//! «Alertas y límites» en los ajustes, y el aviso que lleva hasta allí desde el centro de mando.
use super::*;
use axum::Extension;
use control::{Limits, issues, set_limits};

pub fn banner(db: &Database, h: &bots::Hub) -> Res<String> {
    let mut u = read(db)?.usage;
    u.refresh();
    let a = issues(h, &u);
    Ok(match a.first() {
        None => String::new(),
        Some(v) => format!(
            "<a class=reviewlink href='/crm/ajustes/control'>Avisos · {} — {} →</a>",
            a.len(),
            esc(v)
        ),
    })
}
pub async fn panel(
    State(db): State<Db>,
    Extension(h): Extension<Arc<bots::Hub>>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(perms::M::Automatizaciones, perms::A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    let s = read(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut u = s.usage;
    u.refresh();
    let mut html = ui::header(
        "Ajustes",
        "Alertas y límites",
        "Avisos de las automatizaciones y consumo de inteligencia artificial.",
        "",
    ) + "<div class=cols><article><h2>Estado actual</h2>";
    let a = issues(&h, &u);
    if a.is_empty() {
        html += &format!(
            "<p class=fine-ok>{}Sin avisos activos</p>",
            ui::icon("circle-check")
        )
    }
    for v in a {
        html += &format!("<p class=warn>{}</p>", esc(&v))
    }
    html += &format!(
        "<div class=links><a class=link href='/crm/ajustes/automatizaciones'>Automatizaciones →</a><a class=link href='/crm/agentes'>Agentes →</a></div></article><article><h2>Consumo de la IA</h2>{}{}",
        meter(
            "Peticiones de hoy",
            &format!("{} de {}", u.used(), u.limit),
            u.used().into(),
            u.limit.into()
        ),
        meter(
            "Gasto de este mes, estimado",
            &format!("{} de {}", money(u.spent), money(u.budget)),
            u.spent,
            u.budget
        )
    );
    for (k, v) in &u.counts {
        html += &format!("<div class=row><span>{}</span><b>{v}</b></div>", esc(k))
    }
    let fit = match u.budget / u.rate.max(1) {
        0 => "no sale ninguna".into(),
        1 => "sale una al mes".into(),
        n => format!("salen {n} al mes"),
    };
    html += &format!(
        "</article></div><article><h2>Límites de la IA</h2><p>Al llegar al máximo del día, la IA no contesta hasta mañana. Al llegar al del mes, los proveedores de pago no contestan hasta el mes que viene. El resto del CRM sigue igual.</p><form method=post action='/crm/ajustes/control'><label>Peticiones al día, como mucho<input type=number min=0 max=10000 name=limit value={} required></label><label>Gasto al mes, como mucho (€)<input name=budget inputmode=decimal value='{}' required></label><details class=wide><summary>Cómo se calcula el gasto</summary><p>Cada petición a un proveedor de pago cuenta como {}: con este máximo, {fit}. Es una estimación. El proveedor cobra según el modelo y lo largo del texto, y con los modelos más caros puede ser más: pon también un límite en su web.</p><p>No cuentan las de un programa de tu ordenador, las de un modelo gratuito ni las de una cuenta marcada como gratuita.</p><label>Gasto estimado por petición de pago (€)<input name=rate inputmode=decimal value='{}' required></label></details><button class=primary>Guardar límites</button></form></article>",
        u.limit,
        facturas::decimal(u.budget),
        web::kept(money(u.rate.max(1))),
        facturas::decimal(u.rate.max(1))
    );
    html += "<article><h2>Últimos cambios administrativos</h2>";
    if s.audit.is_empty() {
        html += "<p>Sin cambios registrados.</p>"
    }
    for event in s.audit {
        html += &format!("<p class=klog>{}</p>", noted(&work::readable(&event)))
    }
    html += "</article>";
    Ok(Html(web::settings_page(&html)))
}
/// Cuánto se lleva y cuánto cabe, con su barra.
fn meter(name: &str, text: &str, used: i64, most: i64) -> String {
    let most = most.max(1);
    format!(
        "<div class=cardhead><h3>{name}</h3><b class=num>{text}</b></div><progress max={most} value={} aria-label='{name}'></progress>",
        used.min(most)
    )
}
/// Un apunte ya filtrado por `readable`: su fecha, su mes y su importe se escriben como en las demás
/// pantallas.
fn noted(event: &str) -> String {
    let Some((at, rest)) = dates::split(event) else {
        return esc(event);
    };
    let mut parts: Vec<String> = rest.split(" · ").map(str::to_owned).collect();
    let amount = |v: &str| cents(v).map_or(v.to_owned(), web::amount);
    match parts.get(1).map(String::as_str) {
        Some(work::GOAL) if parts.len() > 3 => {
            parts[2] = dates::month(&parts[2]);
            parts[3] = match parts[3].as_str() {
                "" => "sin objetivo".into(),
                v => amount(v),
            }
        }
        Some(work::PAID | work::CORRECTED) => {
            if let Some(v) = parts.last_mut() {
                *v = amount(v)
            }
        }
        _ => {}
    }
    parts.retain(|p| !p.is_empty());
    format!("{} · {}", dates::moment(at), esc(&parts.join(" · ")))
}
pub async fn limits(State(db): State<Db>, Form(f): Form<Limits>) -> Response {
    if !team::can(perms::M::Automatizaciones, perms::A::Configurar) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match set_limits(&db, f) {
        Ok(()) => Redirect::to("/crm/ajustes/control").into_response(),
        Err(Refusal::Invalid) => web::wrong(
            "",
            "Las peticiones al día van de 0 a 10.000, el gasto al mes, de 0 a 1.000.000 €, y el de cada petición, desde 0,01 €",
        )
        .into_response(),
        Err(e) => StatusCode::from(e).into_response(),
    }
}
