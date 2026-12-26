//! Pantallas de la firma remota: la invitación, dentro del CRM, y la página pública del firmante.
use super::*;
use web::esc;

impl From<Refusal> for StatusCode {
    fn from(e: Refusal) -> Self {
        match e {
            Refusal::Broken => StatusCode::INTERNAL_SERVER_ERROR,
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::Changed => StatusCode::CONFLICT,
            Refusal::Gone => StatusCode::GONE,
        }
    }
}
pub fn panel(c: &Contact, i: usize, d: &docs::Contract) -> String {
    if !team::on(perms::M::Contratos, perms::A::Enviar, c) || team::preview() || origin().is_none()
    {
        return String::new();
    }
    let id = c.id;
    let form = format!(
        "<form method=post action='/crm/invitar/{id}/{i}'><input type=hidden name=hash value='{}'>",
        esc(&d.hash)
    );
    let cancel = if active((id, i)) {
        format!(
            "<p>Hay una invitación activa.</p>{form}<label class=wide><input type=checkbox required> Confirmo que el código entregado deja de valer</label><button class=danger name=op value={}>Revocar código</button></form>",
            InviteOp::Revoke
        )
    } else {
        String::new()
    };
    format!(
        "<details><summary>Firma remota</summary><p>Cualquier persona con el código podrá leer y aceptar esta versión. Comprueba el destinatario antes de compartirlo. Caduca en 48 horas o al reiniciar el CRM.</p>{cancel}{form}<button name=op value={}>Generar código y anular el anterior</button></form></details>",
        InviteOp::Issue
    )
}
#[derive(Deserialize)]
pub struct Invite {
    op: InviteOp,
    hash: String,
}
pub async fn invite(
    State(db): State<Db>,
    Path(key): Path<Key>,
    Form(f): Form<Invite>,
) -> Result<Response, StatusCode> {
    if !team::can(perms::M::Contratos, perms::A::Enviar) || team::preview() || team::agent() {
        return Err(StatusCode::FORBIDDEN);
    }
    let root = origin().ok_or(StatusCode::NOT_FOUND)?;
    let (id, i) = key;
    // El permiso tiene que alcanzar a la ficha del contrato.
    let card = web::find(&db, id)?;
    if !team::on(perms::M::Contratos, perms::A::Enviar, &card) {
        return Err(StatusCode::NOT_FOUND);
    }
    let code = invitation(&db, key, f.op, f.hash)?;
    let back = format!("/crm/p/{id}/{i}");
    let Some(code) = code else {
        return Ok(Redirect::to(&back).into_response());
    };
    Ok(Html(web::page(&format!("<article><h1>Invitación preparada</h1><p>Comparte esta dirección con el firmante y entrégale el código por un canal separado. Solo se muestra una vez. No se ha enviado ningún mensaje.</p><p>{}/firma</p><code>{code}</code><p>Caduca en 48 horas o al reiniciar el CRM.</p><a class=btn href='{back}'>Volver al contrato</a></article>",esc(&root)))).into_response())
}
fn page(body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Firma de contrato</title><style>:root{{color-scheme:light dark}}body{{background:#F7F8FA;color:#101828;font:16px/1.55 ui-sans-serif,system-ui,-apple-system,Segoe UI,Roboto,sans-serif;margin:0 auto;max-width:680px;padding:max(4vw,16px);overflow-wrap:anywhere}}main{{background:#fff;padding:clamp(20px,5%,36px);border:1px solid #E4E7EC;border-radius:16px;box-shadow:0 1px 2px rgba(16,24,40,.05)}}h1{{font-size:24px;line-height:1.25;letter-spacing:-.02em;margin:0 0 12px}}h2{{font-size:17px;margin:20px 0 8px}}label{{display:block;font-size:14px;font-weight:500;color:#4B5870}}input,button,.btn{{font:inherit;font-size:16px;box-sizing:border-box;max-width:100%;min-height:48px;padding:10px 14px;border:1px solid #CDD3DD;border-radius:10px;background:#fff;color:inherit}}.btn{{text-align:center;text-decoration:none}}input:not([type=checkbox]),button,.btn{{display:block;width:100%;margin:8px 0 14px}}input:focus-visible,button:focus-visible{{outline:2px solid #0C8F72;outline-offset:2px}}input[type=checkbox]{{min-height:0;width:20px;height:20px;padding:0;margin:0 8px 0 0;vertical-align:-4px}}button,.btn{{background:#0F3B32;border-color:#0F3B32;color:#fff;font-weight:600;cursor:pointer}}p{{white-space:pre-wrap}}small{{color:#4B5870}}ul{{list-style:none;margin:0;padding:0}}li{{display:flex;justify-content:space-between;gap:16px;padding:10px 0;border-bottom:1px solid #E4E7EC}}li b{{white-space:nowrap}}li small{{display:block}}dl{{margin:0 0 16px}}dt{{color:#4B5870;font-size:14px}}dd{{margin:0 0 10px}}.bad{{color:#B42318;font-weight:600}}[aria-invalid]{{border-color:#B42318}}summary{{cursor:pointer;color:#4B5870;font-size:14px;padding:8px 0}}hr{{border:0;border-top:1px solid #E4E7EC;margin:20px 0}}@media (prefers-color-scheme:dark){{body{{background:#0A0E1A;color:#ECEFF6}}main{{background:#111727;border-color:#222C44}}label,small,dt,summary{{color:#A7B1C6}}li,hr{{border-color:#222C44}}.bad{{color:#FDA29B}}input{{background:#111727;border-color:#34415F}}button,.btn{{background:#EEF1F8;border-color:#EEF1F8;color:#0F3B32}}}}</style><main>{body}</main></html>"
    ))
}
async fn home() -> Html<String> {
    page(&format!(
        "<small>{brand}</small><h1>Revisar contrato</h1><p>{brand} te envía un contrato para que lo leas y, si estás de acuerdo, lo firmes. Escribe el código que te ha dado.</p><form action='/firma' method=post autocomplete=off><label>Código de invitación<input type=password name=code autocomplete=off autocapitalize=none maxlength=32 required></label><button name=op value={}>Ver documento</button></form><small>El código vale 48 horas. Si no lo tienes o ha caducado, pide otro a {brand}.</small>",
        SignOp::View,
        brand = esc(&control::brand())
    ))
}
/// El contrato, con el formulario para aceptarlo.
fn document(r: &Reading) -> Html<String> {
    let Reading {
        brand,
        client,
        quote: q,
        contract: d,
        preview,
        name,
        lacks,
    } = r;
    let mut html = format!(
        "<small>{} · {}</small><h1>Contrato de servicios</h1><dl><dt>Lo envía<dd>{}<dt>Cliente<dd>{}</dl><ul>",
        esc(brand),
        esc(&q.number),
        esc(&[&[brand.clone()][..], &control::current().letterhead()]
            .concat()
            .join(" · ")),
        esc(client)
    );
    for l in q.lines() {
        html += &format!(
            "<li><span>{}<small>{} × {} · IVA {} %</small></span><b>{}</b></li>",
            esc(&l.item),
            l.qty,
            web::amount(l.unit),
            l.rate,
            web::amount(l.total())
        )
    }
    let lack = |k: Lack, text: &str| match lacks {
        Some(x) if *x == k => (
            " aria-invalid=true autofocus",
            format!("<p class=bad role=alert>{text}</p>"),
        ),
        _ => ("", String::new()),
    };
    let (on_name, of_name) = lack(
        Lack::Name,
        "No se ha firmado todavía. Escribe tu nombre y tus apellidos: entre 3 y 120 letras.",
    );
    let (on_consent, of_consent) = lack(
        Lack::Consent,
        "No se ha firmado todavía. Marca la casilla si aceptas el contrato.",
    );
    html += &format!(
        "</ul><h2>Total {} · IVA incluido</h2><p>{}</p><p>{}</p>{}<hr><form method=post action='/firma' autocomplete=off><input type=hidden name=code value='{preview}'><label>Nombre y apellidos<input name=name required minlength=3 maxlength=120 value='{}'{on_name}></label>{of_name}<label><input type=checkbox name=consent value=yes required{on_consent}> He leído y acepto las condiciones y los importes de este contrato. Firmo con mi nombre.</label>{of_consent}<button name=op value={sign}>Firmar y aceptar</button></form><small>Se registrarán tu nombre, la fecha y la versión aceptada. El código acredita el acceso a la invitación. No se comprueba tu identidad mediante certificado.</small>",
        web::amount(q.total),
        esc(&q.terms),
        esc(&d.body),
        ui::proof(&d.hash),
        esc(name),
        sign = SignOp::Sign
    );
    page(&html)
}
/// Lo que se lleva quien firma.
fn receipt(number: &str, sig: &str) -> Html<String> {
    let facts = docs::accepted(sig).map_or_else(
        || format!("<p>{}</p>", esc(&dates::spoken(sig).0)),
        |a| {
            format!(
                "<dl><dt>Contrato<dd>{} · {}<dt>Lo ha firmado<dd>{}<dt>Fecha<dd>{}<dt>Forma<dd>{}</dl>",
                esc(&control::brand()),
                esc(number),
                esc(a.who),
                dates::dated(a.at),
                esc(a.how)
            )
        },
    );
    let marks: String = dates::spoken(sig).1.into_iter().map(ui::proof).collect();
    page(&format!(
        "<h1>Aceptación registrada</h1>{facts}{marks}<p>Guarda esta página como justificante. El código ya no se puede volver a usar.</p>"
    ))
}
/// Por qué no se sigue y qué puede hacer quien firma. `signing`: ya había leído el contrato.
fn stopped(why: Refusal, signing: bool) -> Html<String> {
    let brand = esc(&control::brand());
    let (title, text) = match why {
        Refusal::Gone if signing => (
            "No se ha registrado la firma",
            format!("Ha pasado demasiado tiempo desde que abriste el contrato, o {brand} lo ha cambiado. Vuelve a entrar con el código que te dieron. Si ya no sirve, pide otro a {brand}."),
        ),
        Refusal::Gone => (
            "Ese código no sirve",
            format!("Puede que le falte alguna letra, que hayan pasado las 48 horas, que ya se haya usado o que {brand} haya cambiado el contrato. Cópialo otra vez entero y, si no entra, pide otro a {brand}."),
        ),
        Refusal::Invalid | Refusal::Missing | Refusal::Changed => (
            "No se ha podido leer lo que has enviado",
            "No se ha registrado nada. Vuelve a escribir el código y repite el paso.".into(),
        ),
        Refusal::Broken => (
            "Ahora mismo no se puede completar",
            "Hay un problema en el servidor y no se ha registrado nada. Espera un minuto y vuelve a intentarlo.".into(),
        ),
    };
    page(&format!(
        "<h1>{title}</h1><p>{text}</p><a class=btn href='/firma'>Volver a escribir el código</a>"
    ))
}
async fn submit(
    State(db): State<Db>,
    h: HeaderMap,
    form: Result<Form<Input>, axum::extract::rejection::FormRejection>,
) -> Response {
    let mut origins = h.get_all("origin").iter();
    if origins.next().and_then(|v| v.to_str().ok()) != origin().as_deref()
        || origins.next().is_some()
    {
        return (StatusCode::FORBIDDEN, stopped(Refusal::Invalid, false)).into_response();
    }
    let Form(f) = match form {
        Ok(form) => form,
        Err(e) => return (e.status(), stopped(Refusal::Invalid, false)).into_response(),
    };
    let signing = f.op == SignOp::Sign;
    match process(&db, f) {
        Ok(Reply::Read(r)) => {
            let status = if r.lacks.is_some() {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::OK
            };
            (status, document(&r)).into_response()
        }
        Ok(Reply::Signed(number, sig)) => receipt(&number, &sig).into_response(),
        Err(e) => (StatusCode::from(e), stopped(e, signing)).into_response(),
    }
}
pub fn router(db: Db) -> Router {
    if origin().is_none() {
        return Router::new();
    }
    Router::new()
        .route("/firma", get(home).post(submit))
        .layer(axum::extract::DefaultBodyLimit::max(2048))
        .with_state(db)
}
