//! Quién puede entrar: los dominios de la empresa y las empresas de fuera, con lo que se le abre a
//! cada una.
use super::*;
use org::{Partner, Place};

const HERE: &str = "/dominios";

pub async fn entry() -> Page {
    team::need(M::Seguridad, A::Ver)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let may = g.can(M::Seguridad, A::Configurar) && !team::preview();
    let mut body = domains(org, &g, may) + "<h2>Empresas de fuera</h2>";
    if org.entry.partners.is_empty() {
        body += "<article><p>No hay ninguna. Aquí puedes abrir solo algunos módulos a quien no es de tu empresa, como una gestoría o un colaborador.</p></article>"
    }
    for p in &org.entry.partners {
        body += &partner(org, p, may)
    }
    if may && g.can(M::Roles, A::Crear) {
        body += &create(&g)
    }
    Ok(page(
        HERE,
        "Quién puede entrar",
        "Los correos que se admiten en tu CRM. Nadie entra solo por tener uno: además, tienes que darle de alta.",
        "",
        &body,
    ))
}
/// Las personas con cuenta, agrupadas por el dominio de su correo.
fn in_use(org: &Org) -> Vec<(&str, usize)> {
    let mut all: BTreeMap<&str, usize> = BTreeMap::new();
    for u in org.users.iter().filter(|u| u.status != Status::Archived) {
        if let Some((_, d)) = u.login.rsplit_once('@') {
            *all.entry(d).or_default() += 1
        }
    }
    all.into_iter().collect()
}
fn domains(org: &Org, g: &Grant, may: bool) -> String {
    let list = &org.entry.domains;
    let used: Vec<String> = in_use(org)
        .iter()
        .map(|(d, n)| {
            let people = crate::import::wizard::plural(*n, "persona", "personas");
            format!("{} ({people})", esc(d))
        })
        .collect();
    let now = if list.is_empty() {
        "<p>Ahora mismo se admite <b>cualquier dominio</b>: puedes dar de alta a personas con cualquier correo.</p>".to_owned()
    } else {
        format!(
            "<p>Solo entran correos de <b>{}</b> y los de las empresas de fuera que añadas más abajo. Con otro correo no se puede entrar ni dar de alta a nadie.</p>",
            esc(&list.join(", "))
        )
    };
    let mut s = format!(
        "<article><h2>Dominios de tu empresa</h2>{now}<p class=muted>En uso: {}.</p>",
        used.join(", ")
    );
    if may {
        let own = g.login.rsplit('@').next().unwrap_or_default();
        s += &format!(
            "{}{}<label class=wide>Dominios que pueden entrar<textarea name=dominios rows=3 maxlength=2000 placeholder='{}' spellcheck=false>{}</textarea><small>Lo que va detrás de la arroba, uno por línea. En blanco, cualquiera.</small></label><label class=wide><input type=checkbox name=confirmar value=si> Guardar aunque alguna persona con cuenta deje de poder entrar</label>{}</form>",
            post(HERE),
            hidden("volver", format!("{BASE}{HERE}")),
            esc(own),
            esc(&list.join("\n")),
            button(Op::Domains, "primary", "Guardar los dominios"),
        )
    }
    s + "</article>"
}
fn partner(org: &Org, p: &Partner, may: bool) -> String {
    let (cells, secret) = (org.role_cells(&p.role), org.role_hidden(&p.role));
    let people: String = org
        .people_of(p.id)
        .iter()
        .map(|u| person_row(u, &u.login, &status_badge(u.status)))
        .collect();
    let mut s = format!(
        "<article><h2>{}</h2><dl class=kv><dt>Entran con<dd>{}</dl><div class=cols><div><h3>Qué puede usar</h3><ul>{}</ul><a class=link href='{BASE}/roles/{}'>Afinar sus permisos →</a></div><div><h3>Personas</h3>{}</div></div>",
        esc(&p.name),
        esc(&p.addresses.join(", ")),
        abilities(&org::lent(&cells), secret),
        esc(&p.role),
        if people.is_empty() {
            "<p class=muted>Todavía no hay nadie de alta con esos correos.</p>"
        } else {
            &people
        }
    );
    if team::can(M::Usuarios, A::Crear) && !team::preview() {
        s += &format!(
            "<p><a class=btn href='{BASE}/usuarios/nuevo'>{}Dar de alta a una persona</a></p>",
            ui::icon("user-plus")
        )
    }
    if may {
        let to = hidden("id", p.id) + &hidden("volver", format!("{BASE}{HERE}"));
        s += &format!(
            "<details><summary>Cambiar el nombre o los correos</summary>{}{to}{}{}</form></details><details><summary>Quitar esta empresa</summary><p>Su gente deja de poder entrar en este instante. Lo que haya hecho en el CRM se conserva.</p>{}{to}<label><input type=checkbox required> Confirmo que deja de tener acceso</label>{}</form></details>",
            post(HERE),
            who(&p.name, &p.addresses.join("\n")),
            button(Op::PartnerSave, "primary", "Guardar"),
            post(HERE),
            button(Op::PartnerDelete, "danger", "Quitar el acceso")
        )
    }
    s + "</article>"
}
fn who(name: &str, addresses: &str) -> String {
    format!(
        "<label>Nombre de la empresa<input name=nombre required maxlength=40 value='{}'></label><label class=wide>Correos de su gente<textarea name=direcciones required rows=3 maxlength=2000 placeholder='gestoria.es' spellcheck=false>{}</textarea><small>Su dominio, si es suyo, o el correo completo de cada persona. Uno por línea.</small></label>",
        esc(name),
        esc(addresses)
    )
}
/// Abrir módulos a otra empresa. Solo se ofrece lo que tiene quien los abre.
fn create(g: &Grant) -> String {
    let mut s = format!(
        "<article><details><summary>Dar acceso a una empresa de fuera</summary><p>Elige qué módulos puede usar. Es también su tope: nadie que entre con esos correos podrá pasar de ahí.</p>{}{}{}",
        post(HERE),
        hidden("volver", format!("{BASE}{HERE}")),
        who("", "")
    );
    for group in perms::GROUPS {
        let rows: String = matrix::modules(group)
            .filter(|m| org::lendable(**m) && g.can(**m, A::Ver))
            .map(|m| {
                format!(
                    "<label>{}<select name='m.{}'><option value=''>No</option><option value=ver>Solo ver</option><option value=trabajar>Ver y trabajar</option></select></label>",
                    esc(m.label()),
                    m.key()
                )
            })
            .collect();
        if !rows.is_empty() {
            s += &format!("<fieldset class='wide lend'><legend>{group}</legend>{rows}</fieldset>")
        }
    }
    s + &format!(
        "<fieldset class='wide modo'><legend>Sobre qué fichas</legend><label><input type=radio name=alcance value=suyas checked> <span><b>Solo las que les asignes</b><small>Recomendado. No ven a los demás clientes.</small></span></label><label><input type=radio name=alcance value=todas> <span><b>Todas las de la empresa</b><small>Por ejemplo, para una gestoría que necesita ver todas las facturas.</small></span></label></fieldset><label class=wide><input type=checkbox name=importes value=si> Puede ver los importes</label>{}</form></details></article>",
        button(Op::PartnerCreate, "primary", "Dar acceso")
    )
}
pub async fn entry_save(
    State(db): State<Db>,
    Extension(access): Extension<Arc<auth::Access>>,
    headers: HeaderMap,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    let mut f = Fields(pairs);
    let ours = [
        Op::Domains,
        Op::PartnerCreate,
        Op::PartnerSave,
        Op::PartnerDelete,
    ];
    if !ours.contains(&f.op()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // Si vuelve de la verificación, los módulos ya vienen convertidos.
    if f.op() == Op::PartnerCreate && !f.has("convertido") {
        let (cells, added) = matrix::lend(&f);
        f.0.retain(|(k, _)| !k.starts_with("p."));
        f.0.extend(matrix::fields(&cells));
        f.0.push(("convertido".into(), "1".into()));
        if !added.is_empty() {
            f.0.push(note(format!(
                "Se ha añadido «Ver» en {} porque lo demás lo necesita.",
                added.join(", ")
            )))
        }
    }
    let path = format!("{BASE}{HERE}");
    run(&db, &access, &headers, &path, f).await
}
/// De qué empresa de fuera es una persona, o si su dominio ya no se admite, para sus fichas.
pub(super) fn origin_badge(org: &Org, u: &User) -> String {
    match org.place(&u.login) {
        Place::House => String::new(),
        Place::Partner(p) => ui::badge("info", &format!("De fuera · {}", esc(&p.name))),
        Place::Outside => ui::badge("danger", "Su dominio no se admite"),
    }
}
