//! Preferencias de cada persona: avisos, firma y su buzón personal.
use super::*;
pub async fn mine(
    State(db): State<Db>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    let me = me(&db);
    if me.login.is_empty() {
        return Err(StatusCode::FORBIDDEN);
    }
    let off = if team::preview() { " disabled" } else { "" };
    let want = link::wanted(&me.login);
    let boxes: String = link::Notice::ALL
        .iter()
        .map(|n| {
            format!(
                "<label class=wide><input type=checkbox name=aviso value={n}{}> {}</label>",
                checked(want.contains(n)),
                n.label()
            )
        })
        .collect();
    let signature = store()
        .meta(&format!("firma|{}", me.login))
        .unwrap_or_default();
    let mut body = format!(
        "<article class=card><h2>Avisos</h2><form method=post action='/crm/buzon/preferencias' class=stack><input type=hidden name=op value={}>{boxes}<p class=mhint>Llegan a los dispositivos en los que hayas activado el correo en <a href='/crm/ajustes/iphone'>App y avisos</a>. Por privacidad el aviso solo dice que hay novedades en el correo: ni direcciones ni asuntos aparecen en la pantalla bloqueada.</p><button class=primary{off}>Guardar avisos</button></form></article>\
         <article class=card><h2>Mi firma</h2><form method=post action='/crm/buzon/preferencias' class=stack><input type=hidden name=op value={}><label>Firma (texto). Tiene preferencia sobre la de la cuenta y la de la empresa.<textarea name=firma rows=5 maxlength=2000>{}</textarea></label><button{off}>Guardar firma</button></form></article>",
        MineOp::Notices,
        MineOp::Signature,
        esc(&clean::html_text(&signature)),
    );
    let live = org::live();
    let others: Vec<&org::User> = active(&live)
        .into_iter()
        .filter(|u| u.login != me.login)
        .collect();
    for a in store()
        .accounts()
        .into_iter()
        .filter(|a| a.personal && a.owner == me.login && !team::preview())
    {
        body += &personal_box(&a, &others);
    }
    Ok(Html(web::page(&format!(
        "<style>{}</style><div class=cpage>{}{}{body}</div>",
        ui::MAIL.as_str(),
        ui::header(
            "Correo",
            "Mis preferencias de correo",
            "Avisos, firma y buzón personal.",
            &ui::back("/crm/buzon", "Bandeja")
        ),
        notice(&q),
    ))))
}
/// Un buzón personal, visto por su titular: delegarlo, compartirlo o vaciarlo del CRM.
fn personal_box(a: &Account, others: &[&org::User]) -> String {
    format!(
        "<article class=card><h2>Mi buzón personal · {}</h2><p class=mhint>Es privado: solo lo ves tú. Puedes delegarlo en personas concretas o convertirlo en un buzón compartido. Ambas decisiones quedan en el registro de actividad.</p><form method=post action='/crm/buzon/preferencias' class=stack><input type=hidden name=op value={}><input type=hidden name=id value={}><fieldset><legend>Delegar la lectura en</legend>{}</fieldset><button>Guardar delegación</button></form><details><summary>Convertirlo en buzón compartido</summary><form method=post action='/crm/buzon/preferencias' class=stack><input type=hidden name=op value={}><input type=hidden name=id value={}><p class=mhint>Dejará de ser personal: quien administra el correo podrá decidir qué personas y equipos lo ven. No se puede deshacer desde aquí.</p><label class=wide><input type=checkbox name=confirmar value=si required> Entiendo que mi buzón dejará de ser privado</label><button>Convertir en compartido</button></form></details><p><a class=btn href='/crm/ajustes/correo/retirar/{}'>Eliminar del CRM los mensajes de este buzón…</a></p></article>",
        esc(&a.address),
        MineOp::Delegate,
        a.id,
        people_boxes(others, &a.users),
        MineOp::Share,
        a.id,
        a.id
    )
}
/// Guarda las preferencias de la persona. Devuelve el aviso que se le enseña.
pub fn mine_save(db: &Database, me: &Me, f: &org::Fields) -> Result<&'static str, StatusCode> {
    Ok(prefs::change(db, me, f)?)
}
