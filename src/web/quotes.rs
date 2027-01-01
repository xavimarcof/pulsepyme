//! Un presupuesto en pantalla: el documento, sus acciones y, en borrador, su edición.
use super::*;
use crate::mail::Way;
use perms::{A, M};

pub async fn print(
    State(db): State<Db>,
    Path((id, idx)): Path<(u64, usize)>,
) -> Result<Html<String>, StatusCode> {
    let c = find_on(&db, id, M::Presupuestos, A::Ver)?;
    let q = c.quotes.get(idx).ok_or(StatusCode::NOT_FOUND)?;
    let draft = q.status == QuoteStatus::Draft
        && team::on(M::Presupuestos, A::Editar, &c)
        && !team::preview();
    let s = team::with_money_of(M::Presupuestos, &c, || {
        let way = mail::way(&c, idx);
        let mut s = actions(&c, q, id, idx, &way);
        if let Way::Missing(what) = way {
            let mark = draft && team::on(M::Presupuestos, A::Aprobar, &c);
            s += &mail::missing(what, mark)
        }
        s += &mail::quote_note(&db, &c, idx);
        s += &answer(&c, q, id, idx);
        s += "<article class=doc>";
        s += &heading(&c, q);
        s += &lines(q, id, idx, draft);
        s += &totals(q);
        s += "</article>";
        if draft {
            s += &edit(&db, q, id, idx)?
        }
        s += &by_hand(&c, q, id, idx, &way);
        Ok::<_, StatusCode>(s + &docs::panel(&c, idx))
    })?;
    Ok(Html(page(&s)))
}
/// Volver a la ficha, mandárselo al cliente, descargar el PDF y escribirle.
fn actions(c: &Contact, q: &Quote, id: u64, idx: usize, way: &Way) -> String {
    let frozen = team::preview();
    let draft = q.status == QuoteStatus::Draft;
    let send = send(q, way, "");
    let download = if team::on(M::Presupuestos, A::Descargar, c) && !frozen {
        format!(
            "<a class='btn{}' href='/crm/pdf/{id}/{idx}'>{}Descargar PDF</a>",
            if draft && !send.is_empty() {
                ""
            } else {
                " primary"
            },
            ui::icon("download")
        )
    } else {
        String::new()
    };
    // Con un borrador, escribir aparte llevaría a mandarlo sin marcar. Sin cuenta, a ninguna parte.
    let apart = matches!(way, Way::Missing(_)) || (draft && !send.is_empty());
    let write = if frozen || apart {
        String::new()
    } else {
        mail::write_link(id, &format!("Presupuesto {}", q.number), "btn")
    };
    let bill =
        if q.status == QuoteStatus::Accepted && team::on(perms::M::Facturacion, perms::A::Ver, c) {
            format!(
                "<a class=btn href='/crm/facturas/{}'>{}Ficha fiscal y facturación</a>",
                esc(&q.number),
                ui::icon("receipt-euro")
            )
        } else {
            String::new()
        };
    format!(
        "<aside>{}{send}{download}{bill}{write}</aside>",
        ui::back(
            &format!("/crm/f/{id}"),
            &format!("Ficha de {}", esc(&c.name))
        )
    )
}
/// El botón con el que se le manda al cliente por correo, si la persona puede.
pub(super) fn send(q: &Quote, way: &Way, class: &str) -> String {
    let Way::Open(to) = way else {
        return String::new();
    };
    let (main, label) = match q.status {
        QuoteStatus::Draft => (" primary", "Enviar al cliente"),
        _ => ("", "Volver a enviar"),
    };
    format!(
        "<a class='btn{main}{class}' href='{}'>{}{label}</a>",
        esc(to),
        ui::icon("send")
    )
}
/// Apuntar lo que ha contestado el cliente, cuando ya se le ha mandado.
fn answer(c: &Contact, q: &Quote, id: u64, idx: usize) -> String {
    let may = team::on(M::Presupuestos, A::Aprobar, c) && !team::preview();
    if q.status != QuoteStatus::Sent || !may {
        return String::new();
    }
    format!(
        "<article><h2>¿Qué ha contestado?</h2><p>Si lo acepta, aparece su proyecto y ya se puede facturar. No se puede volver atrás.</p>{}</article>",
        mark(q, id, idx)
    )
}
/// Cambiar a mano en qué ha quedado. Nada, si ya está aceptado o rechazado.
pub(super) fn mark(q: &Quote, id: u64, idx: usize) -> String {
    let options: String = match q.status {
        QuoteStatus::Draft => &[QuoteStatus::Sent][..],
        QuoteStatus::Sent => &[QuoteStatus::Accepted, QuoteStatus::Rejected],
        _ => return String::new(),
    }
    .iter()
    .map(|s| format!("<option>{s}</option>"))
    .collect();
    format!(
        "{}<input type=hidden name=index value={idx}><select aria-label='Estado del presupuesto {1}' name=status required><option value=''>Marcar {1} como…</option>{options}</select><button>Actualizar</button></form>",
        start(id, Op::QuoteStatus),
        q.number
    )
}
/// Para quien usa otro programa de correo: marcarlo a mano y llevarse el PDF o un correo ya hecho.
fn by_hand(c: &Contact, q: &Quote, id: u64, idx: usize, way: &Way) -> String {
    let may = |a| team::on(M::Presupuestos, a, c) && !team::preview();
    let draft = q.status == QuoteStatus::Draft;
    let mut s = String::new();
    if draft && may(A::Aprobar) {
        s += &format!(
            "<p>Márcalo antes de mandarlo: mientras es borrador, el PDF lleva esa palabra. Al marcarlo no se manda ningún correo, y se agenda revisar la respuesta.</p>{}<input type=hidden name=index value={idx}><button name=status value={}>Marcar {} como enviado</button></form>",
            start(id, Op::QuoteStatus),
            QuoteStatus::Sent,
            q.number
        )
    }
    let eml = format!("/crm/correo/{id}/{idx}");
    if may(A::Descargar) && ui::allowed(&eml) {
        s += &format!(
            "<p><a class=link href='{eml}'>Descargar borrador con PDF (.eml) ↓</a></p><small>Se abre con tu programa de correo. Revisa el destinatario antes de enviar.</small>"
        )
    }
    if s.is_empty() {
        return s;
    }
    let open = draft && !matches!(way, Way::Open(_));
    format!(
        "<article id=otro><details{}><summary>Enviarlo con otro programa de correo</summary>{s}</details></article>",
        if open { " open" } else { "" }
    )
}
fn heading(c: &Contact, q: &Quote) -> String {
    let (name, email) = q.recipient(c);
    format!(
        "<div class=dochead><h2 class=pul-quote>{}</h2><div><small class=eyebrow>Presupuesto</small><h1>{}</h1><p>{} {}</p></div></div><div class=docto><small class=eyebrow>Cliente</small><h2>{}</h2><p>{}</p></div>",
        esc(&control::brand()),
        q.number,
        format!("{}{}", ui::date(&q.date), q.validity()),
        ui::quote(q.status),
        esc(name),
        esc(email)
    )
}
/// Los conceptos. En borrador se pueden quitar mientras quede otro.
fn lines(q: &Quote, id: u64, idx: usize, draft: bool) -> String {
    let mut s = String::from("<div class=lines>");
    let lines = q.lines();
    let print = sales::print(&lines);
    for (i, l) in lines.iter().enumerate() {
        s += &format!(
            "<div class=row><div><b>{}</b><small>{} · {}</small></div><b class=num>{}</b>",
            esc(&l.item),
            web::kept(format!("{} × {}", l.qty, money(l.unit))),
            web::kept(format!("IVA {} % ({})", l.rate, money(l.tax()))),
            money(l.total())
        );
        if draft && lines.len() > 1 {
            s += &format!(
                "{}<input type=hidden name=index value={idx}><input type=hidden name=seen value={print}><button class='sm ghost' name=row value={i}>Quitar</button></form>",
                start(id, Op::Unline)
            )
        }
        s += "</div>";
    }
    s + "</div>"
}
fn totals(q: &Quote) -> String {
    let mut s = format!(
        "<div class=sums><div class=row><span>Base imponible</span><b class=num>{}</b></div><div class=row><span>IVA</span><b class=num>{}</b></div><h2 class='row total'><span>Total</span> <span class=num>{}</span></h2></div>",
        money(q.total - q.tax),
        money(q.tax),
        money(q.total)
    );
    if !q.terms.is_empty() {
        s += &format!(
            "<div><small class=eyebrow>Condiciones</small><p class=terms>{}</p></div>",
            esc(&q.terms)
        )
    }
    s
}
/// Añadir un concepto y cambiar las condiciones de un borrador.
fn edit(db: &Database, q: &Quote, id: u64, idx: usize) -> Result<String, StatusCode> {
    Ok(format!(
        "<div class=cols><article><h2>Añadir concepto</h2>{}</article><article><h2>Condiciones y validez</h2>{}<input type=hidden name=index value={idx}><input type=hidden name=seen value={}><label>Válido hasta<input type=date name=expires min='{}' value='{}'></label><label>Revisar tras el envío (días)<input type=number name=review_days min=1 max=365 required value={}></label><textarea class=wide aria-label='Condiciones y validez' maxlength=1000 name=text rows=4>{}</textarea><button>Guardar condiciones</button></form></article></div>",
        line_form(db, id, Some(idx))?,
        start(id, Op::Terms),
        sales::terms_print(q),
        esc(&q.date),
        esc(&q.expires),
        q.review_days,
        esc(&q.terms)
    ))
}
/// Formulario para añadir un concepto, del catálogo o a mano. Sin `idx`, crea el presupuesto.
pub(super) fn line_form(db: &Database, id: u64, idx: Option<usize>) -> Result<String, StatusCode> {
    let op = if idx.is_some() { Op::Line } else { Op::Quote };
    let prefix = format!(
        "{}<input type=hidden name=index value={}>",
        start(id, op),
        idx.unwrap_or(0)
    );
    let qty =
        "<label>Unidades<input name=qty type=number min=1 max=10000 value=1 required></label>";
    let btn = if idx.is_some() {
        "Añadir línea"
    } else {
        "Crear borrador"
    };
    let mut opts = String::new();
    for p in sales::catalog(db)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .iter()
        .filter(|p| p.active)
    {
        opts += &format!(
            "<option value={}>{} · {} + {} % IVA</option>",
            p.id,
            esc(&p.name),
            money(p.unit),
            p.rate
        );
    }
    let mut s = String::new();
    let own = if opts.is_empty() {
        "Concepto"
    } else {
        "O escríbelo tú"
    };
    if !opts.is_empty() {
        let btn = if idx.is_some() {
            btn
        } else {
            "Usar esta tarifa"
        };
        s += &format!(
            "{prefix}<label class=wide>Del catálogo<select name=product required><option value=''>Elige del catálogo…</option>{opts}</select></label>{qty}<button>{btn}</button></form><hr>"
        )
    }
    s += &format!(
        "{prefix}<label class=wide>{own}<input name=text maxlength=1000 required></label>{qty}<label>Precio unitario (€)<input name=price inputmode=decimal required></label><label>IVA (%)<input type=number name=rate min=0 max=100 value=21 required></label><button>{btn}</button></form>"
    );
    Ok(s)
}
