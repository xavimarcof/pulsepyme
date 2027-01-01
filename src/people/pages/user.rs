//! Ficha de una persona: sus datos, su rol, su acceso, lo que tiene asignado y su actividad.
//! `?ver=permisos` enseña en su lugar los permisos efectivos.
use super::*;

/// La ficha de una persona tal como la ve quien la abre.
struct Card<'a> {
    org: &'a Org,
    g: &'a Grant,
    u: &'a User,
    /// ¿Es la propia persona?
    me: bool,
    /// ¿Tiene vinculada su aplicación autenticadora?
    enrolled: bool,
    /// Campo oculto con su identificador, para los formularios.
    to: String,
}
pub async fn user(
    State(db): State<Db>,
    Extension(access): Extension<Arc<auth::Access>>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Query(show): Query<Show>,
) -> Page {
    team::need(M::Usuarios, A::Ver)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let u = org.user(id).ok_or(StatusCode::NOT_FOUND)?;
    let card = Card {
        org,
        g: &g,
        u,
        me: u.id == g.id,
        enrolled: access.enrolled().contains(&u.login),
        to: hidden("id", id),
    };
    let head = card.head(&show);
    if show.ver == "permisos" {
        return Ok(page(
            "",
            "Permisos efectivos",
            "Lo que esta persona puede hacer de verdad y de dónde sale cada permiso.",
            "",
            &(head + &card.permissions()),
        ));
    }
    let lost = crate::mail::bounce::uninvited(&db, id).map_or(String::new(), |text| {
        format!(
            "<div class='note bad' role=status>{}<div><p><b>{}.</b> Corrige su correo o pásale tú el enlace de la invitación.</p></div></div>",
            ui::icon("mail-warning"),
            esc(&text)
        )
    });
    let mut body = head + &lost + "<div class=cols>" + &card.data() + &card.role() + "</div>";
    body += "<div class=cols>";
    body += &card.access(&card.sessions(&access, &headers));
    body += &card.records(&db);
    body += "</div>";
    body += &card.state();
    body += &card.activity(&db);
    if !card.edits() {
        body = ui::look_only(&body)
    }
    Ok(page("", "Ficha de usuario", "", "", &body))
}
impl Card<'_> {
    /// ¿Puede cambiar algo quien mira? Si no, ve los datos y ningún formulario.
    fn edits(&self) -> bool {
        let may = self.g.can(M::Usuarios, A::Editar);
        self.me || may && (self.u.role != perms::OWNER || self.g.owner)
    }
    fn head(&self, show: &Show) -> String {
        let (org, u) = (self.org, self.u);
        format!(
            "{}<div class=userhead>{}<div><h2>{}</h2><p>{} · {}</p><div class=badges>{}{}{}</div></div></div>{}",
            ui::back(BASE, "Usuarios"),
            face(u, true),
            esc(&u.full()),
            esc(if u.title.is_empty() {
                "Sin cargo"
            } else {
                &u.title
            }),
            esc(&u.login),
            ui::badge(
                if u.role == perms::OWNER { "info" } else { "" },
                &esc(&org.role_name(&u.role))
            ),
            status_badge(u.status) + &entry::origin_badge(org, u),
            if self.enrolled {
                ui::badge("ok", "Doble factor activo")
            } else {
                ui::badge("warn", "Doble factor sin vincular")
            },
            views(
                "Ficha",
                &format!("/usuarios/{}", u.id),
                ["Datos y acceso", "Permisos efectivos"],
                "permisos",
                show
            )
        )
    }
    fn permissions(&self) -> String {
        let (id, u) = (self.u.id, self.u);
        let (cells, hidden) = self.org.effective(u);
        format!(
            "<article><h2>En resumen</h2><ul>{}</ul><p class=muted>Orden de precedencia: una cuenta que no está activa no puede nada; después gana una denegación expresa a la persona; después un permiso personal; después su rol; lo demás está denegado. Sin «Ver» en un módulo, el resto de sus acciones no se aplican.</p>{}</article>{}",
            abilities(&cells, hidden),
            if !self.me && u.status == Status::Active {
                format!(
                    "<form method=post action='/crm/vista-previa'><button name=ver value='u{id}'>{}Ver el CRM como {}</button></form>",
                    ui::icon("eye"),
                    esc(&u.name)
                )
            } else {
                String::new()
            },
            grid::effective(self.org, u)
        )
    }
    fn data(&self) -> String {
        let (org, u, id, to) = (self.org, self.u, self.u.id, &self.to);
        if !self.edits() || team::preview() {
            return self.facts();
        }
        let form = format!(
            "<article><h2>Datos</h2>{}{to}{}<label>Nombre<input name=nombre required maxlength=80 value='{}'></label><label>Apellidos<input name=apellidos maxlength=120 value='{}'></label><label>Correo de contacto<input type=email name=correo maxlength=254 value='{}'></label><label>Teléfono<input name=telefono maxlength=40 value='{}'></label><label>Cargo<input name=cargo maxlength=80 value='{}'></label><label>Fecha de inicio<input type=date name=inicio value='{}'></label><label>Departamento<select name=departamento>{}</select></label><label>Responsable directo<select name=responsable>{}</select></label>{}{}</form>",
            post("/usuarios"),
            hidden("organizacion", 1),
            esc(&u.name),
            esc(&u.surname),
            esc(&u.email),
            esc(&u.phone),
            esc(&u.title),
            esc(&u.start),
            group_options(
                org,
                Kind::Dept,
                org.dept(id).map_or(0, |d| d.id),
                0,
                "Sin departamento"
            ),
            people_options(org, u.manager, id, "Sin responsable"),
            team_boxes(org, id, &[]),
            button(Op::Edit, "primary", "Guardar datos"),
        );
        form + &format!(
            "<details><summary>Foto</summary><form method=post enctype='multipart/form-data' action='{BASE}/usuarios/{id}/foto'><label class=wide>JPEG, PNG o WebP de hasta 100 KB<input type=file name=foto accept='.jpg,.jpeg,.png,.webp'></label><button>Guardar foto</button><small>Envía el formulario vacío para quitar la foto.</small></form></details><dl class=kv><dt>Alta<dd>{} · {}<dt>Último acceso<dd>{}</dl></article>",
            when(u.created),
            esc(&u.created_by),
            when(u.last_seen)
        )
    }
    /// Los mismos datos para quien no los cambia. Sin los que estén vacíos.
    fn facts(&self) -> String {
        let (org, u) = (self.org, self.u);
        let teams: Vec<&str> = (org.groups.iter())
            .filter(|g| g.kind == Kind::Team && g.members.contains(&u.id))
            .map(|g| g.name.as_str())
            .collect();
        let start = if u.start.is_empty() {
            String::new()
        } else {
            ui::date(&u.start)
        };
        let created = format!("{} · {}", when(u.created), esc(&u.created_by));
        let rows: String = [
            ("Correo de contacto", esc(&u.email)),
            ("Teléfono", esc(&u.phone)),
            ("Cargo", esc(&u.title)),
            ("Fecha de inicio", start),
            (
                "Departamento",
                org.dept(u.id).map_or(String::new(), |d| esc(&d.name)),
            ),
            (
                "Responsable directo",
                org.user(u.manager)
                    .map_or(String::new(), |m| esc(&m.full())),
            ),
            ("Equipos", esc(&teams.join(", "))),
            ("Alta", created),
            ("Último acceso", when(u.last_seen)),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("<dt>{k}<dd>{v}"))
        .collect();
        format!("<article><h2>Datos</h2><dl class=kv>{rows}</dl></article>")
    }
    fn role(&self) -> String {
        let (org, g, u, to) = (self.org, self.g, self.u, &self.to);
        let id = u.id;
        let custom: usize = u.custom.values().map(BTreeMap::len).sum();
        let mut s = format!(
            "<article><h2>Rol y permisos</h2><p>{}</p>",
            esc(&org
                .role(&u.role)
                .map(|r| r.description.clone())
                .unwrap_or_default())
        );
        if let org::Place::Partner(p) = org.place(&u.login) {
            s += &format!(
                "<p>Entra por «{}», una empresa de fuera. Su rol y su tope se cambian en <a href='{BASE}/dominios'>Quién puede entrar</a>.</p>",
                esc(&p.name)
            );
            if g.can(M::Usuarios, A::Asignar) && !self.me {
                s += &format!(
                    "<details{}><summary>Quitarle algo solo a esta persona</summary><form method=post action='{BASE}/usuarios/{id}' class=wideform>{}{}<button class=primary>Guardar permisos de esta persona</button></form></details>",
                    if custom > 0 { " open" } else { "" },
                    hidden("permisos", 1),
                    grid::custom_editor(org, u, None),
                )
            }
        } else if g.can(M::Usuarios, A::Asignar) && !self.me {
            s += &format!(
                "{}{to}<label>Rol principal<select name=rol>{}</select></label>{}</form><details{}><summary>Permisos personalizados{}</summary><form method=post action='{BASE}/usuarios/{id}' class=wideform>{}{}<button class=primary>Guardar permisos de esta persona</button></form></details><details><summary>Copiar los permisos de otra persona</summary>{}{to}<label>Copiar de<select name=origen>{}</select></label>{}</form></details>",
                post("/usuarios"),
                role_options(org, &u.role, g),
                button(Op::Role, "", "Cambiar rol"),
                if custom > 0 { " open" } else { "" },
                if custom > 0 {
                    format!(" · {}", import::wizard::plural(custom, "ajuste", "ajustes"))
                } else {
                    String::new()
                },
                hidden("permisos", 1),
                grid::custom_editor(org, u, None),
                post("/usuarios"),
                people_options(org, 0, id, "Elige…"),
                button(Op::Copy, "", "Copiar rol y ajustes"),
            );
        } else if self.me {
            s += "<p class=muted>Nadie puede cambiar su propio rol ni sus propios permisos.</p>"
        }
        s + &format!(
            "<a class=link href='{BASE}/usuarios/{id}?ver=permisos'>Ver permisos efectivos →</a></article>"
        )
    }

    // ── Acceso y seguridad ──

    /// Sesiones abiertas de la persona, si quien mira puede conocerlas.
    fn sessions(&self, access: &auth::Access, headers: &HeaderMap) -> Vec<auth::Open> {
        if !self.g.can(M::Seguridad, A::Ver) && !self.me {
            return vec![];
        }
        access
            .sessions(headers)
            .into_iter()
            .filter(|s| s.user == self.u.login)
            .collect()
    }
    fn access(&self, sessions: &[auth::Open]) -> String {
        let to = &self.to;
        let mut s = String::from("<article><h2>Acceso y sesiones</h2>");
        if sessions.is_empty() {
            s += "<p class=muted>No tiene sesiones abiertas ahora mismo.</p>"
        }
        let may_close = self.g.can(M::Seguridad, A::Configurar) || self.me;
        for open in sessions {
            let close = if may_close {
                format!(
                    "{}{to}{}{}</form>",
                    post("/usuarios"),
                    hidden("sesion", &open.id),
                    button(Op::Session, "sm", "Cerrar")
                )
            } else {
                String::new()
            };
            s += &session_row(open, &close)
        }
        if may_close && !sessions.is_empty() {
            s += &format!(
                "{}{to}{}</form>",
                post("/usuarios"),
                button(Op::Sessions, "", "Cerrar todas sus sesiones")
            );
        }
        s + &self.invitation() + &self.password() + &self.reset() + "</article>"
    }
    /// Su invitación en vigor y, si aún no ha entrado, el botón para generar otra.
    fn invitation(&self) -> String {
        let (g, u, to) = (self.g, self.u, &self.to);
        let mut s = String::new();
        let now = org::now();
        if let Some(inv) = self
            .org
            .invites
            .iter()
            .rev()
            .find(|i| i.user == u.id && i.open(now))
        {
            let what = match inv.kind {
                org::InviteKind::Password => "Enlace para cambiar la contraseña",
                org::InviteKind::Root => "Enlace creado en el servidor",
                _ => "Invitación vigente",
            };
            s += &format!(
                "<div class=row><div><b>{what}</b><small>Creada por {} · caduca {}</small></div>{}</div>",
                esc(&org::name_of(&inv.by)),
                when(inv.expires),
                if g.can(M::Seguridad, A::Configurar) {
                    format!(
                        "{}{}{}</form>",
                        post("/usuarios"),
                        hidden("id", inv.id),
                        button(Op::Revoke, "sm", "Revocar")
                    )
                } else {
                    String::new()
                }
            );
        }
        let may = org::relinks(g, u, org::private());
        if u.status == Status::Pending && g.can(M::Usuarios, A::Crear) && may && !self.me {
            s += &format!(
                "{}{to}{}</form>",
                post("/usuarios"),
                button(Op::Invite, "", "Generar un enlace de invitación nuevo")
            );
        }
        s
    }
    /// Un enlace para quien ha olvidado la contraseña y conserva su aplicación.
    fn password(&self) -> String {
        if !self.g.can(M::Seguridad, A::Configurar)
            || self.me
            || self.u.status != Status::Active
            || !self.enrolled
        {
            return String::new();
        }
        format!(
            "<details><summary>Ha olvidado la contraseña</summary><p>Crea un enlace de un solo uso para que elija otra. Le pedirá un código de su aplicación autenticadora, así que solo le sirve a esa persona. Hasta que lo use no cambia nada.</p>{}{}{}</form></details>",
            post("/usuarios"),
            self.to,
            button(Op::Password, "", "Crear el enlace")
        )
    }
    /// Volver a empezar: contraseña, aplicación, sesiones, conectores y enlace nuevos.
    fn reset(&self) -> String {
        let (u, to) = (self.u, &self.to);
        if !self.g.can(M::Seguridad, A::Configurar)
            || self.me
            || !matches!(u.status, Status::Active | Status::Pending)
        {
            return String::new();
        }
        format!(
            "<details><summary>Restablecer su acceso</summary><p>Para cuando ha perdido el móvil o hay dudas de quién lo usa. Borra su contraseña, desvincula su aplicación autenticadora, cierra sus sesiones, revoca sus conectores y crea un enlace nuevo de un solo uso.</p>{}{to}<label><input type=checkbox required> Entiendo que tendrá que elegir otra contraseña y volver a vincular su aplicación</label>{}</form></details>",
            post("/usuarios"),
            button(Op::Reset, "danger", "Restablecer acceso")
        )
    }
    /// Lo que tiene asignado, con la opción de pasarlo a otra persona.
    fn records(&self, db: &Database) -> String {
        let (org, u, to) = (self.org, self.u, &self.to);
        let load = workload(db).get(&u.login).copied().unwrap_or_default();
        let mut s = format!(
            "<article><h2>Registros asignados</h2><div class=stats><div>Clientes<strong>{}</strong></div><div>{}<strong>{}</strong></div><div>Oportunidades<strong>{}</strong></div><div>Proyectos<strong>{}</strong></div></div><small>Las tareas y seguimientos acompañan a su ficha o a su proyecto.</small>",
            load[0],
            nivel::say("Leads"),
            load[1],
            load[2],
            load[3]
        );
        if self.g.can(M::Usuarios, A::Asignar) && load.iter().sum::<usize>() > 0 {
            s += &format!(
                "<details><summary>Reasignar sus registros</summary>{}{to}<label>Pasan a<select name=destino>{}</select></label><fieldset><legend>Qué se reasigna</legend><div class=chk>{}</div></fieldset><label><input type=checkbox required> Confirmo la reasignación. Cada ficha anota el cambio en su historial.</label>{}</form></details>",
                post("/usuarios"),
                people_options(org, 0, u.id, "Sin asignar"),
                [
                    (Records::Clients, "Clientes"),
                    (Records::Leads, "Leads"),
                    (Records::Deals, "Oportunidades"),
                    (Records::Projects, "Proyectos"),
                ]
                .map(|(kind, label)| format!(
                    "<label><input type=checkbox name=tipo value={kind} checked> {}</label>",
                    nivel::say(label)
                ))
                .concat(),
                button(Op::Reassign, "", "Reasignar"),
            );
        }
        s + "</article>"
    }
    /// Suspender, reactivar o archivar la cuenta. Nunca la propia ni la cuenta raíz.
    fn state(&self) -> String {
        let (g, u, to) = (self.g, self.u, &self.to);
        if self.me || u.login == org::root() {
            return String::new();
        }
        let mut state = String::new();
        // Lo que dejó programado sale a su hora aunque ya no entre: se dice antes de darle de baja.
        let waiting = match crate::mail::scheduled_by(&u.login) {
            0 => String::new(),
            1 => "<p><b>Tiene un correo programado, que saldrá a su hora.</b> Si no debe salir, cancélalo antes en la bandeja de salida.</p>".into(),
            n => format!("<p><b>Tiene {n} correos programados, que saldrán a su hora.</b> Si no deben salir, cancélalos antes en la bandeja de salida.</p>"),
        };
        if matches!(u.status, Status::Active | Status::Pending) && g.can(M::Usuarios, A::Archivar) {
            state += &format!(
                "<details><summary>Suspender el acceso</summary><p>Deja de poder entrar en este instante: se cierran sus sesiones, se borran su contraseña y su doble factor y se revocan sus conectores y dispositivos. Sus clientes, documentos e historial no se tocan.</p>{waiting}{}{to}<label><input type=checkbox required> Confirmo la suspensión</label>{}</form></details>",
                post("/usuarios"),
                button(Op::Suspend, "danger", "Suspender")
            );
        }
        if matches!(u.status, Status::Suspended | Status::Archived)
            && g.can(M::Usuarios, A::Restaurar)
            && org::relinks(g, u, org::private())
        {
            state += &format!(
                "{}{to}{}</form>",
                post("/usuarios"),
                button(Op::Reactivate, "primary", "Reactivar con un enlace nuevo")
            );
        }
        if u.status != Status::Archived && g.can(M::Usuarios, A::Archivar) {
            state += &format!(
                "<details><summary>Archivar</summary><p>Para personas que ya no trabajan en la empresa. Desaparece de las listas y no puede entrar; su historial y sus registros se conservan.</p>{waiting}{}{to}<label><input type=checkbox required> Confirmo el archivado</label>{}</form></details>",
                post("/usuarios"),
                button(Op::Archive, "danger", "Archivar")
            );
        }
        if g.login == org::root() && u.status == Status::Active && u.last_seen > 0 {
            state += &format!(
                "<details><summary>Cederle la propiedad de la instalación</summary><p>Pasa a ser quien tiene la última palabra: nadie puede suspenderle ni quitarle el rol, y es a quien se le recupera el acceso desde el servidor. Tú sigues siendo propietario, pero otro propietario ya podrá cambiarte el rol.</p>{}{to}<label><input type=checkbox name=confirmar value=si required> Confirmo que le cedo la propiedad</label>{}</form></details>",
                post("/usuarios"),
                button(Op::Handover, "danger", "Ceder la propiedad")
            );
        }
        if state.is_empty() {
            return state;
        }
        format!("<article><h2>Estado de la cuenta</h2>{state}</article>")
    }
    /// Lo último que ha hecho o que se ha hecho con su cuenta.
    fn activity(&self, db: &Database) -> String {
        if !self.g.can(M::Auditoria, A::Ver) {
            return String::new();
        }
        let login = &self.u.login;
        let mark = format!("({login})");
        let events = org::events(db, 0, 8, |e| e.target.contains(&mark) || e.actor == *login);
        if events.is_empty() {
            return String::new();
        }
        let mut s = String::from("<article><h2>Actividad reciente</h2><ol class=tl>");
        for e in events {
            s += &format!(
                "<li><span>{} · {}</span><small>{} · {} · {}</small></li>",
                org::action_label(&e.action),
                esc(&e.after),
                when(e.at),
                esc(&org::name_of(&e.actor)),
                esc(e.origin.text())
            )
        }
        s + &format!(
            "</ol><a class=link href='{BASE}/registro?q={}'>Ver todo →</a></article>",
            pct(login)
        )
    }
}
/// Guarda los permisos personales desde la ficha.
pub async fn user_save(
    State(db): State<Db>,
    Extension(access): Extension<Arc<auth::Access>>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    if !team::can(M::Usuarios, A::Asignar) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let f = Fields(pairs);
    let (db, access, headers) = (&db, &*access, &headers);
    let live = org::live();
    let Some(u) = live.org.user(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let role = live.org.role_cells(&u.role);
    let mut fields = vec![
        Op::Permissions.field(),
        ("id".to_owned(), id.to_string()),
        ("codigo".to_owned(), f.get("codigo").to_owned()),
    ];
    // Si vuelve de la verificación, los campos ya vienen convertidos.
    if f.0.iter().any(|(k, _)| k.starts_with("p.")) || f.has("convertido") {
        fields.extend(
            f.0.iter()
                .filter(|(k, _)| k.starts_with("p.") || k.starts_with("c.") || k == NOTE)
                .cloned(),
        );
    } else {
        let (custom, lost) = matrix::read_custom(&f, &role, &u.custom);
        fields.extend(custom);
        fields.push(note(lost));
    }
    fields.push(("convertido".into(), "1".into()));
    fields.push(("permisos".into(), "1".into()));
    run(
        db,
        access,
        headers,
        &format!("{BASE}/usuarios/{id}"),
        Fields(fields),
    )
    .await
}
