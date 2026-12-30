//! El directorio decide quién puede qué. Aquí se comprueban, además de los casos concretos,
//! las reglas que no puede romper ninguna secuencia de operaciones, venga de quien venga.
use super::*;

const NOW: i64 = 1_790_000_000;
const ROOT_LOGIN: &str = "ana@demo.example";

fn fields(v: &[(&str, &str)]) -> Fields {
    Fields(
        v.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    )
}
/// Ana es la propietaria de la instalación; Bruno administra; los demás son comerciales,
/// salvo Gema (contabilidad) y Óscar (solo lectura).
fn company() -> Org {
    let mut org = fresh();
    org.found(ROOT_LOGIN, &Founder::default(), NOW);
    for (name, role) in [
        ("bruno", ADMIN),
        ("carlos", perms::SALES),
        ("laura", perms::SALES),
        ("gema", "contabilidad"),
        ("oscar", "solo-lectura"),
    ] {
        assert!(org.role(role).is_some(), "no existe el rol {role}");
        let id = org.fresh_id();
        org.users.push(User {
            id,
            login: format!("{name}@demo.example"),
            name: name.into(),
            role: role.into(),
            ..Default::default()
        });
    }
    org
}
fn id(org: &Org, name: &str) -> u64 {
    org.by_login(&format!("{name}@demo.example"))
        .expect(name)
        .id
}
fn act(org: &Org, who: &str, elevated: bool, f: &[(&str, &str)]) -> Out<(Org, Change)> {
    let g = org.grant(org.user(id(org, who)).unwrap());
    let cx = Ctx {
        g: &g,
        now: NOW,
        elevated,
        private: true,
    };
    plan(org, &cx, &fields(f))
}
/// Aplica una operación que tiene que salir bien.
fn done(org: &mut Org, who: &str, f: &[(&str, &str)]) -> Change {
    let (next, change) = act(org, who, true, f).unwrap_or_else(|e| panic!("{f:?}: {}", e.text()));
    *org = next;
    change
}
fn denied(org: &Org, who: &str, f: &[(&str, &str)], why: &str) {
    match act(org, who, true, f) {
        Err(Fail::Denied(t)) => assert!(t.contains(why), "{f:?}: {t}"),
        Err(e) => panic!("{f:?}: se esperaba una denegación y es «{}»", e.text()),
        Ok(_) => panic!("{f:?}: {who} no debería poder hacerlo"),
    }
}
fn refused(org: &Org, who: &str, f: &[(&str, &str)], why: &str) {
    match act(org, who, true, f) {
        Err(Fail::Invalid(t)) => assert!(t.contains(why), "{f:?}: {t}"),
        Err(e) => panic!("{f:?}: se esperaba un dato no válido y es «{}»", e.text()),
        Ok(_) => panic!("{f:?}: no debería aceptarse"),
    }
}

#[test]
fn alta_con_invitacion_o_directa() {
    let mut org = company();
    let base = [("op", "crear"), ("nombre", "Nora"), ("rol", perms::SALES)];
    let with = |more: &[(&'static str, &'static str)]| [&base[..], more].concat();
    let c = done(&mut org, "bruno", &with(&[("login", "nora@demo.example")]));
    let nora = org.user(c.outcome.user).unwrap().clone();
    assert_eq!(nora.status, Status::Pending);
    assert_eq!(nora.created_by, "bruno@demo.example");
    // El enlace se entrega una vez; en el directorio solo queda su huella.
    let (_, link) = &c.outcome.links[0];
    let token = link.strip_prefix("/crm/unirse/").unwrap();
    let kept = serde_json::to_string(&org).unwrap();
    assert!(!kept.contains(token) && kept.contains(&digest(token)));
    let c = done(
        &mut org,
        "bruno",
        &with(&[("login", "pau@demo.example"), ("modo", "activar")]),
    );
    assert_eq!(org.user(c.outcome.user).unwrap().status, Status::Active);
    assert!(c.outcome.links.is_empty());

    refused(
        &org,
        "bruno",
        &with(&[("login", "NORA@demo.example")]),
        "Ya existe",
    );
    refused(&org, "bruno", &with(&[("login", "sin arroba")]), "completo");
    refused(
        &org,
        "bruno",
        &with(&[("login", "x@demo.example"), ("inicio", "31/12/2026")]),
        "fecha",
    );
    denied(
        &org,
        "carlos",
        &with(&[("login", "x@demo.example")]),
        "Usuarios",
    );
}
#[test]
fn lo_delicado_pide_el_segundo_factor() {
    let org = company();
    let carlos = id(&org, "carlos").to_string();
    for f in [
        vec![("op", "rol"), ("id", &carlos), ("rol", "contabilidad")],
        vec![("op", "permisos"), ("id", &carlos)],
        vec![("op", "duplicar"), ("id", &carlos), ("origen", "1")],
        vec![("op", "acceso"), ("id", &carlos)],
        vec![("op", "rol_guardar"), ("id", perms::SALES)],
        vec![("op", "rol_fabrica"), ("id", perms::SALES)],
        vec![("op", "aprobar"), ("id", "1")],
        // En un alta, solo si nace con permisos de administrar o ajustes personales.
        vec![
            ("op", "crear"),
            ("login", "n@demo.example"),
            ("nombre", "N"),
            ("rol", ADMIN),
        ],
        // Y no se esquiva haciéndolo en bloque.
        vec![
            ("op", "masivo"),
            ("confirmar", "si"),
            ("accion", "rol"),
            ("ids", &carlos),
            ("rol", ADMIN),
        ],
    ] {
        assert!(
            matches!(act(&org, "ana", false, &f), Err(Fail::Verify)),
            "{f:?}"
        );
    }
}
#[test]
fn nadie_se_asciende_ni_asciende_por_encima_de_si_mismo() {
    let org = company();
    let (ana, bruno, carlos) = (id(&org, "ana"), id(&org, "bruno"), id(&org, "carlos"));
    let (ana, bruno, carlos) = (&*ana.to_string(), &*bruno.to_string(), &*carlos.to_string());
    denied(
        &org,
        "carlos",
        &[("op", "rol"), ("id", carlos), ("rol", ADMIN)],
        "Usuarios",
    );
    denied(
        &org,
        "bruno",
        &[("op", "rol"), ("id", bruno), ("rol", OWNER)],
        "propia cuenta",
    );
    denied(
        &org,
        "bruno",
        &[("op", "rol"), ("id", carlos), ("rol", OWNER)],
        "Solo un propietario",
    );
    denied(
        &org,
        "bruno",
        &[("op", "suspender"), ("id", ana)],
        "propietario",
    );
    denied(
        &org,
        "bruno",
        &[
            ("op", "crear"),
            ("login", "n@demo.example"),
            ("nombre", "N"),
            ("rol", OWNER),
        ],
        "Solo un propietario",
    );
    denied(
        &org,
        "ana",
        &[("op", "rol"), ("id", ana), ("rol", ADMIN)],
        "propia cuenta",
    );
}
#[test]
fn quien_delega_usuarios_no_reparte_lo_que_no_tiene() {
    let mut org = company();
    let (carlos, laura) = (
        id(&org, "carlos").to_string(),
        id(&org, "laura").to_string(),
    );
    // Laura recibe la gestión de usuarios, pero sigue sin ver la contabilidad.
    done(
        &mut org,
        "ana",
        &[
            ("op", "permisos"),
            ("id", &laura),
            ("p.usuarios.ver", "5"),
            ("p.usuarios.crear", "5"),
            ("p.usuarios.asignar", "5"),
        ],
    );
    denied(
        &org,
        "laura",
        &[("op", "rol"), ("id", &carlos), ("rol", "contabilidad")],
        "que tú no tienes",
    );
    denied(
        &org,
        "laura",
        &[
            ("op", "permisos"),
            ("id", &carlos),
            ("p.usuarios.ver", "5"),
            ("p.seguridad.ver", "5"),
            ("p.seguridad.configurar", "5"),
        ],
        "que tú no tienes",
    );
    denied(
        &org,
        "laura",
        &[
            ("op", "rol"),
            ("id", &id(&org, "bruno").to_string()),
            ("rol", perms::SALES),
        ],
        "más permisos que tú",
    );
    // Lo que sí tiene, sí lo puede dar.
    done(
        &mut org,
        "laura",
        &[("op", "permisos"), ("id", &carlos), ("p.usuarios.ver", "5")],
    );
}
#[test]
fn siempre_queda_un_propietario_y_el_de_la_instalacion_no_se_toca() {
    let mut org = company();
    let (ana, bruno) = (id(&org, "ana").to_string(), id(&org, "bruno").to_string());
    done(
        &mut org,
        "ana",
        &[("op", "rol"), ("id", &bruno), ("rol", OWNER)],
    );
    for op in ["suspender", "archivar", "acceso"] {
        denied(&org, "bruno", &[("op", op), ("id", &ana)], "protegidos");
    }
    denied(
        &org,
        "bruno",
        &[("op", "rol"), ("id", &ana), ("rol", ADMIN)],
        "protegidos",
    );
    let c = done(
        &mut org,
        "ana",
        &[
            ("op", "crear"),
            ("login", "socio@demo.example"),
            ("nombre", "Socio"),
            ("rol", OWNER),
            ("p.contactos.ver", "1"),
            ("c.email", "ocultar"),
        ],
    );
    let socio = org.user(c.outcome.user).unwrap();
    assert!(socio.custom.is_empty() && socio.fields.is_empty());
    // Un propietario no lleva recortes personales, aunque se envíen.
    done(
        &mut org,
        "ana",
        &[("op", "permisos"), ("id", &bruno), ("p.contactos.ver", "0")],
    );
    assert!(org.user(id(&org, "bruno")).unwrap().custom.is_empty());
}
#[test]
fn suspender_corta_todos_los_accesos_y_volver_exige_enlace_nuevo() {
    let mut org = company();
    let carlos = id(&org, "carlos").to_string();
    for (op, to) in [
        ("suspender", Status::Suspended),
        ("archivar", Status::Archived),
    ] {
        let c = done(&mut org, "bruno", &[("op", op), ("id", &carlos)]);
        let login = "carlos@demo.example".to_owned();
        assert_eq!(org.by_login(&login).unwrap().status, to);
        for (what, set) in [
            ("sesiones", &c.effects.kill),
            ("doble factor", &c.effects.wipe),
            ("conectores", &c.effects.revoke),
        ] {
            assert!(set.contains(&login), "{op}: {what}");
        }
        refused(&org, "bruno", &[("op", op), ("id", &carlos)], "Ya está");
    }
    let c = done(&mut org, "bruno", &[("op", "reactivar"), ("id", &carlos)]);
    assert_eq!(
        org.by_login("carlos@demo.example").unwrap().status,
        Status::Pending
    );
    assert_eq!(c.outcome.links.len(), 1);
    // Un enlace nuevo anula el anterior.
    done(&mut org, "bruno", &[("op", "invitar"), ("id", &carlos)]);
    let open = org.invites.iter().filter(|i| i.open(NOW)).count();
    assert_eq!((org.invites.len(), open), (2, 1));
}
#[test]
fn jerarquias_y_grupos_sin_ciclos() {
    let mut org = company();
    let [b, c, l] = ["bruno", "carlos", "laura"].map(|n| id(&org, n).to_string());
    let edit = |who: &str, boss: &str| {
        vec![
            ("op".to_owned(), "editar".to_owned()),
            ("id".into(), who.into()),
            ("nombre".into(), "X".into()),
            ("responsable".into(), boss.into()),
        ]
    };
    let run = |org: &Org, f: Vec<(String, String)>| {
        let v: Vec<(&str, &str)> = f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        act(org, "ana", true, &v)
    };
    org = run(&org, edit(&c, &b)).ok().unwrap().0;
    org = run(&org, edit(&l, &c)).ok().unwrap().0;
    assert!(matches!(run(&org, edit(&b, &l)), Err(Fail::Invalid(t)) if t.contains("ciclo")));
    assert!(matches!(run(&org, edit(&b, &b)), Err(Fail::Invalid(t)) if t.contains("ciclo")));

    let up = done(
        &mut org,
        "ana",
        &[
            ("op", "grupo_crear"),
            ("nombre", "Ventas"),
            ("tipo", "departamento"),
        ],
    );
    let up = up.outcome.group.to_string();
    let down = done(
        &mut org,
        "ana",
        &[
            ("op", "grupo_crear"),
            ("nombre", "Norte"),
            ("tipo", "departamento"),
            ("padre", &up),
        ],
    );
    let down = down.outcome.group.to_string();
    refused(
        &org,
        "ana",
        &[
            ("op", "grupo_guardar"),
            ("id", &up),
            ("nombre", "Ventas"),
            ("padre", &down),
        ],
        "depender de sí mismo",
    );
    refused(
        &org,
        "ana",
        &[("op", "grupo_borrar"), ("id", &up)],
        "dependen de él",
    );
}
#[test]
fn editar_un_equipo_no_basta_para_cambiar_quien_lo_forma() {
    let mut org = company();
    done(
        &mut org,
        "ana",
        &[
            ("op", "grupo_crear"),
            ("tipo", "equipo"),
            ("nombre", "Norte"),
        ],
    );
    let norte = org.groups[0].id.to_string();
    let laura = id(&org, "laura").to_string();
    // Laura puede editar equipos, pero no asignar personas.
    let n = org.users.iter().position(|u| u.name == "laura").unwrap();
    org.users[n].custom = fields(&[
        ("p.usuarios.ver", "5"),
        ("p.equipos.ver", "5"),
        ("p.equipos.editar", "5"),
        ("p.equipos.asignar", "0"),
    ])
    .cells(true);
    let base = [
        ("op", "grupo_guardar"),
        ("id", norte.as_str()),
        ("nombre", "Norte y centro"),
    ];
    done(&mut org, "laura", &base);
    assert_eq!(org.groups[0].name, "Norte y centro");
    for extra in [
        &[("responsable", laura.as_str())][..],
        &[("miembros", "1"), ("miembro", laura.as_str())],
    ] {
        denied(&org, "laura", &[&base, extra].concat(), "Asignar");
    }
}
#[test]
fn nadie_amplia_lo_que_ve_cambiando_equipos() {
    let mut org = company();
    let ids = ["carlos", "laura", "gema"].map(|n| id(&org, n).to_string());
    let [carlos, laura, gema] = ids.each_ref().map(String::as_str);
    for (kind, name, who) in [
        ("departamento", "Ventas", laura),
        ("departamento", "Oficina", gema),
        ("equipo", "Norte", laura),
    ] {
        let f = [("op", "grupo_crear"), ("tipo", kind), ("nombre", name)];
        let who = [("miembros", "1"), ("miembro", who)];
        done(&mut org, "ana", &[&f[..], &who].concat());
    }
    let group = |org: &Org, n: &str| {
        let found = org.groups.iter().find(|g| g.name == n);
        found.unwrap().id.to_string()
    };
    let (ventas, oficina, norte) = (
        group(&org, "Ventas"),
        group(&org, "Oficina"),
        group(&org, "Norte"),
    );
    // Laura edita equipos y ve los contactos de su departamento.
    let n = org.users.iter().position(|u| u.name == "laura").unwrap();
    let may = |scope: &'static str| {
        fields(&[
            ("p.usuarios.ver", "5"),
            ("p.equipos.ver", "5"),
            ("p.equipos.editar", "5"),
            ("p.equipos.asignar", "5"),
            ("p.contactos.ver", scope),
        ])
        .cells(true)
    };
    org.users[n].custom = may("4");
    let save = |g: &'static str| move |id| [("op", "grupo_guardar"), ("id", id), ("nombre", g)];
    let under = [
        &save("Oficina")(oficina.as_str())[..],
        &[("padre", ventas.as_str())],
    ]
    .concat();
    denied(&org, "laura", &under, "ampliaría");
    let join = [
        &save("Norte")(norte.as_str())[..],
        &[("miembros", "1"), ("miembro", laura), ("miembro", carlos)],
    ]
    .concat();
    denied(&org, "laura", &join, "ampliaría");
    // Lo mismo, si lo que ve no depende de ello.
    org.users[n].custom = may("5");
    for scoped in &mut org.users {
        if scoped.name == "laura" {
            scoped.role = ADMIN.into()
        }
    }
    done(&mut org, "laura", &join);
    done(&mut org, "laura", &under);
}
#[test]
fn el_objetivo_de_un_equipo_solo_lo_cambia_quien_lo_ve() {
    let mut org = company();
    let base = [("op", "grupo_crear"), ("nombre", "Norte")];
    done(
        &mut org,
        "ana",
        &[&base[..], &[("objetivo", "15000,50")]].concat(),
    );
    let norte = org.groups[0].id.to_string();
    // Laura edita y crea equipos, y solo ve los importes de sus presupuestos.
    let n = org.users.iter().position(|u| u.name == "laura").unwrap();
    let may = [
        ("p.usuarios.ver", "5"),
        ("p.equipos.ver", "5"),
        ("p.equipos.crear", "5"),
        ("p.equipos.editar", "5"),
    ];
    org.users[n].custom = fields(&may).cells(true);
    let base = [
        ("op", "grupo_guardar"),
        ("id", norte.as_str()),
        ("nombre", "Norte y centro"),
    ];
    for sent in [&[][..], &[("objetivo", "")]] {
        done(&mut org, "laura", &[&base, sent].concat());
        assert_eq!(
            (org.groups[0].name.as_str(), org.groups[0].goal),
            ("Norte y centro", 1_500_050)
        );
    }
    // Acertar con el que hay contesta lo mismo que fallar.
    for sent in ["15000,50", "1", "mucho"] {
        denied(
            &org,
            "laura",
            &[&base[..], &[("objetivo", sent)]].concat(),
            "ver los importes",
        );
    }
    let new = [("op", "grupo_crear"), ("nombre", "Sur"), ("objetivo", "1")];
    denied(&org, "laura", &new, "ver los importes");
    done(&mut org, "laura", &new[..2]);
    assert_eq!(org.groups[1].goal, 0);
    // Con los importes de todos los presupuestos falta aún el centro de mando.
    for (more, sees) in [
        (
            &[
                ("p.presupuestos.ver", "5"),
                ("p.presupuestos.importes", "5"),
            ][..],
            false,
        ),
        (
            &[
                ("p.presupuestos.ver", "5"),
                ("p.presupuestos.importes", "5"),
                ("p.mando.ver", "5"),
                ("p.mando.importes", "5"),
            ],
            true,
        ),
    ] {
        org.users[n].custom = fields(&[&may, more].concat()).cells(true);
        assert_eq!(sees_goals(&org.grant(&org.users[n])), sees);
        let set = [&base[..], &[("objetivo", "20000")]].concat();
        assert_eq!(act(&org, "laura", true, &set).is_ok(), sees);
    }
    // Quien lo ve lo quita dejándolo vacío. Si el formulario no lo lleva, se conserva.
    done(&mut org, "ana", &base);
    assert_eq!(org.groups[0].goal, 1_500_050);
    done(&mut org, "ana", &[&base[..], &[("objetivo", "")]].concat());
    assert_eq!(org.groups[0].goal, 0);
}
#[test]
fn una_persona_solo_tiene_un_departamento() {
    let mut org = company();
    let carlos = id(&org, "carlos");
    let c = carlos.to_string();
    for name in ["Ventas", "Obras"] {
        done(
            &mut org,
            "ana",
            &[
                ("op", "grupo_crear"),
                ("nombre", name),
                ("tipo", "departamento"),
                ("miembros", "1"),
                ("miembro", &c),
            ],
        );
    }
    let mine: Vec<&str> = org
        .groups
        .iter()
        .filter(|g| g.members.contains(&carlos))
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(mine, ["Obras"]);
    refused(
        &org,
        "ana",
        &[
            ("op", "grupo_crear"),
            ("nombre", "ventas"),
            ("tipo", "departamento"),
        ],
        "ese nombre",
    );
}
#[test]
fn los_roles_en_uso_y_los_protegidos_no_se_archivan() {
    let mut org = company();
    refused(
        &org,
        "ana",
        &[("op", "rol_archivar"), ("id", perms::SALES)],
        "2 personas",
    );
    for r in [OWNER, ADMIN] {
        denied(
            &org,
            "ana",
            &[("op", "rol_archivar"), ("id", r)],
            "protegidos",
        );
        denied(
            &org,
            "ana",
            &[("op", "rol_guardar"), ("id", r), ("nombre", "x")],
            "protegidos",
        );
    }
    let c = done(
        &mut org,
        "ana",
        &[
            ("op", "rol_crear"),
            ("base", perms::SALES),
            ("nombre", "Becario"),
        ],
    );
    let r = c.outcome.role;
    refused(
        &org,
        "ana",
        &[("op", "rol_duplicar"), ("id", &r), ("nombre", "BECARIO")],
        "ese nombre",
    );
    refused(
        &org,
        "ana",
        &[("op", "rol_fabrica"), ("id", &r)],
        "predefinidos",
    );
    // Quitarle todo a un rol tiene efecto en quien lo lleva.
    let laura = id(&org, "laura").to_string();
    done(
        &mut org,
        "ana",
        &[("op", "rol"), ("id", &laura), ("rol", &r)],
    );
    done(
        &mut org,
        "ana",
        &[("op", "rol_guardar"), ("id", &r), ("nombre", "Becario")],
    );
    let g = org.grant(org.by_login("laura@demo.example").unwrap());
    assert!(!g.can(M::Contactos, A::Ver) && !g.can(M::Leads, A::Ver));
}
#[test]
fn en_bloque_se_salta_a_quien_no_se_puede_y_lo_dice() {
    let org = company();
    let ids: Vec<String> = ["ana", "carlos", "laura"]
        .iter()
        .map(|n| id(&org, n).to_string())
        .collect();
    let mut f = vec![
        ("op", "masivo"),
        ("accion", "suspender"),
        ("confirmar", "si"),
    ];
    f.extend(ids.iter().map(|i| ("ids", i.as_str())));
    let (next, c) = act(&org, "bruno", true, &f).ok().unwrap();
    assert!(
        c.outcome
            .message
            .starts_with("2 personas actualizadas. Omitidas: ana"),
        "{}",
        c.outcome.message
    );
    assert_eq!(next.by_login(ROOT_LOGIN).unwrap().status, Status::Active);
    assert_eq!(c.effects.kill.len(), 2);
    refused(&org, "bruno", &[f[0], f[1], ("ids", &ids[1])], "Confirma");
}
#[test]
fn una_solicitud_se_autoriza_con_los_permisos_de_quien_la_aprueba() {
    let mut org = company();
    let carlos = id(&org, "carlos").to_string();
    let steps = |f: &[(&str, &str)]| vec![fields(f).0];
    for (n, by, s) in [
        (
            900,
            "bruno",
            steps(&[("op", "rol"), ("id", &carlos), ("rol", OWNER)]),
        ),
        (901, "bruno", steps(&[("op", "suspender"), ("id", &carlos)])),
        (
            902,
            "bruno",
            steps(&[("op", "rol_guardar"), ("id", perms::SALES), ("nombre", "x")]),
        ),
    ] {
        org.requests.push(Request {
            id: n,
            at: NOW,
            by: format!("{by}@demo.example"),
            origin: Origin::Mcp,
            title: "T".into(),
            steps: s,
            status: RequestStatus::Pending,
            ..Default::default()
        });
    }
    denied(
        &org,
        "bruno",
        &[("op", "aprobar"), ("id", "900")],
        "Solo un propietario",
    );
    denied(
        &org,
        "ana",
        &[("op", "aprobar"), ("id", "902")],
        "no permitida",
    );
    denied(
        &org,
        "carlos",
        &[("op", "aprobar"), ("id", "901")],
        "Usuarios",
    );
    done(&mut org, "bruno", &[("op", "aprobar"), ("id", "901")]);
    assert_eq!(
        org.by_login("carlos@demo.example").unwrap().status,
        Status::Suspended
    );
    refused(
        &org,
        "bruno",
        &[("op", "aprobar"), ("id", "901")],
        "resuelta",
    );
}
/// De hoy, sin valor y de una versión que esta no conoce: ni cambia el texto ni cambia la huella.
#[test]
fn lo_guardado_se_lee_y_se_escribe_igual() {
    for (origin, status, kind) in [
        ("mcp", "pendiente", "restablecer"),
        ("", "", ""),
        ("telefono", "aplazada", "visita"),
    ] {
        let json = format!(
            r#"{{"id":900,"at":{NOW},"by":"","origin":"{origin}","title":"","detail":[],"steps":[[["op","fundir"]]],"status":"{status}","decided_by":"","decided_at":0}}"#
        );
        let request: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&request).unwrap(), json);
        assert_eq!(request.open(NOW), status == "pendiente");
        // Una operación que ya no existe se enseña y se puede rechazar, pero no aplicar.
        if request.open(NOW) {
            let mut org = company();
            org.requests.push(request);
            let f = [("op", "aprobar"), ("id", "900")];
            denied(&org, "ana", &f, "no permitida");
            done(&mut org, "ana", &[("op", "rechazar"), ("id", "900")]);
        }
        let json = format!(
            r#"{{"id":1,"user":2,"hash":"","created":0,"expires":0,"by":"","used":0,"revoked":0,"kind":"{kind}"}}"#
        );
        let invite: Invite = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&invite).unwrap(), json);
        let event = Event {
            seq: 1,
            origin: Origin::stored(origin),
            action: "fundir".into(),
            ..Default::default()
        };
        let body = ["", "1", "0", "", origin, "fundir", "", "", "", ""].join("\u{1f}");
        assert_eq!(event.seal(), digest(&body));
    }
}
/// Un cambio denegado se anota con el nombre de la operación, no con el de la acción.
#[test]
fn toda_operacion_tiene_rotulo_en_el_registro() {
    for op in Op::ALL {
        assert_ne!(action_label(op.text()), "Otra acción", "{op}");
    }
    let mut seen = std::collections::HashSet::new();
    for action in Action::ALL {
        assert_ne!(action.label(), "Otra acción", "{action}");
        assert!(seen.insert(action.label()), "{action}: rótulo repetido");
    }
    // El mismo texto que el apunte de quien entra: se queda con el rótulo de este.
    assert_eq!(action_label("acceso"), "Acceso");
    assert_eq!(action_label("correo_mover"), "Otra acción");
}
#[test]
fn la_vista_previa_no_cambia_nada() {
    let org = company();
    let mut g = org.grant(org.by_login(ROOT_LOGIN).unwrap());
    g.preview = Some("Carlos".into());
    let cx = Ctx {
        g: &g,
        now: NOW,
        elevated: true,
        private: true,
    };
    for op in OPS {
        let f = fields(&[
            ("op", op.text()),
            ("id", "2"),
            ("nombre", "X"),
            ("login", "n@demo.example"),
            ("rol", perms::SALES),
            ("base", perms::SALES),
            ("dominios", "demo.example"),
            ("direcciones", "gestoria.example"),
            ("p.agenda.ver", "5"),
        ]);
        if let Ok((next, _)) = plan(&org, &cx, &f) {
            panic!("{op} se ha aplicado en vista previa: {}", next == org)
        }
    }
}

// ── Quién puede entrar ──

const ALTA: [(&str, &str); 3] = [("op", "crear"), ("nombre", "Nora"), ("rol", perms::SALES)];
fn alta<'a>(login: &'a str) -> Vec<(&'a str, &'a str)> {
    [&ALTA[..], &[("login", login)]].concat()
}
/// Una gestoría que ve las facturas y trabaja con los contactos que le asignen.
fn gestoria(org: &mut Org) -> Partner {
    let f = [
        ("op", "externa_crear"),
        ("nombre", "Gestoría Ríos"),
        ("direcciones", "gestoria.example, marta@gmail.com"),
        ("p.contactos.ver", "1"),
        ("p.contactos.editar", "1"),
        ("p.usuarios.ver", "5"),
    ];
    done(org, "ana", &f);
    org.entry.partners[0].clone()
}
#[test]
fn sin_dominios_se_admite_cualquiera_y_con_ellos_solo_esos() {
    let mut org = company();
    done(&mut org, "bruno", &alta("eva@cualquiera.example"));
    done(
        &mut org,
        "ana",
        &[
            ("op", "dominios"),
            ("dominios", " @Demo.Example ;cualquiera.example"),
        ],
    );
    assert_eq!(org.entry.domains, ["demo.example", "cualquiera.example"]);
    for login in [
        "iker@otra.example",
        "iker@sub.demo.example",
        "iker@demo.example.otra.example",
    ] {
        refused(&org, "bruno", &alta(login), "Solo pueden entrar correos de");
    }
    done(&mut org, "bruno", &alta("iker@DEMO.example"));
    // Volver a dejarlo en blanco lo abre otra vez a cualquiera.
    done(&mut org, "ana", &[("op", "dominios"), ("dominios", "")]);
    done(&mut org, "bruno", &alta("noa@otra.example"));
}
#[test]
fn cerrar_un_dominio_avisa_y_deja_fuera_a_su_gente() {
    let mut org = company();
    let c = done(
        &mut org,
        "bruno",
        &[&alta("eva@fuera.example")[..], &[("modo", "activar")]].concat(),
    );
    let eva = c.outcome.user;
    let f = [("op", "dominios"), ("dominios", "demo.example")];
    refused(&org, "ana", &f, "Dejarían de entrar: Nora");
    let c = done(&mut org, "ana", &[&f[..], &[("confirmar", "si")]].concat());
    assert!(c.effects.kill.contains("eva@fuera.example"));
    let u = org.user(eva).unwrap();
    assert_eq!(
        (u.status, org.standing(u)),
        (Status::Active, Status::Suspended)
    );
    // Ni un enlace nuevo ni restablecerlo la vuelven a meter.
    let who = eva.to_string();
    refused(
        &org,
        "ana",
        &[("op", "contrasena"), ("id", &who)],
        "Solo pueden entrar",
    );
    // Al admitir otra vez su dominio entra como antes.
    done(
        &mut org,
        "ana",
        &[
            ("op", "dominios"),
            ("dominios", "demo.example fuera.example"),
        ],
    );
    assert_eq!(org.standing(org.user(eva).unwrap()), Status::Active);
}
#[test]
fn los_dominios_solo_los_cambia_quien_lleva_la_seguridad_y_no_se_queda_fuera() {
    let org = company();
    for who in ["carlos", "gema", "oscar"] {
        denied(
            &org,
            who,
            &[("op", "dominios"), ("dominios", "demo.example")],
            "Seguridad",
        );
        let f = [
            ("op", "externa_crear"),
            ("nombre", "X"),
            ("direcciones", "x.example"),
            ("p.agenda.ver", "1"),
        ];
        denied(&org, who, &f, "Seguridad");
    }
    denied(
        &org,
        "bruno",
        &[
            ("op", "dominios"),
            ("dominios", "otra.example"),
            ("confirmar", "si"),
        ],
        "Te quedarías fuera",
    );
    for (list, why) in [
        ("empresa", "no es un dominio válido"),
        ("-x.es", "no es un dominio válido"),
        ("1.2.3.4", "no es un dominio válido"),
        ("ana@demo.example", "es un correo"),
        ("demo.example <script>", "no es un dominio válido"),
    ] {
        refused(&org, "ana", &[("op", "dominios"), ("dominios", list)], why);
    }
    // Sin un código reciente no se cambia nada de esto.
    for op in [
        Op::Domains,
        Op::PartnerCreate,
        Op::PartnerSave,
        Op::PartnerDelete,
        Op::Password,
        Op::Reactivate,
        Op::Invite,
    ] {
        assert!(op.critical(), "{op}");
    }
}
#[test]
fn una_empresa_de_fuera_entra_solo_a_lo_que_se_le_abre() {
    let mut org = company();
    done(
        &mut org,
        "ana",
        &[("op", "dominios"), ("dominios", "demo.example")],
    );
    let p = gestoria(&mut org);
    // La administración del CRM no se abre a nadie de fuera, aunque se pida.
    assert_eq!(org.role_cells(&p.role).get(M::Usuarios, A::Ver), NONE);
    // Se pida el rol que se pida, entra con el suyo.
    let c = done(
        &mut org,
        "bruno",
        &[&alta("luis@gestoria.example")[..], &[("rol", ADMIN)]].concat(),
    );
    let luis = c.outcome.user.to_string();
    let g = org.grant(org.user(c.outcome.user).unwrap());
    assert_eq!(g.role, p.role);
    assert!(
        g.can(M::Contactos, A::Editar)
            && !g.can(M::Presupuestos, A::Ver)
            && !g.can(M::Usuarios, A::Ver)
    );
    // Un correo suelto de un dominio que no se admite, sí; el de al lado, no.
    done(&mut org, "bruno", &alta("marta@gmail.com"));
    refused(&org, "bruno", &alta("otra@gmail.com"), "Solo pueden entrar");
    // Ni otro rol, ni copiar los permisos de otro, ni un permiso suelto pasan del tope.
    let laura = id(&org, "laura").to_string();
    for f in [
        vec![("op", "rol"), ("id", &luis), ("rol", perms::SALES)],
        vec![("op", "duplicar"), ("id", &luis), ("origen", &laura)],
    ] {
        assert!(act(&org, "ana", true, &f).is_err(), "{f:?}");
    }
    if let Ok((next, _)) = act(
        &org,
        "ana",
        true,
        &[
            ("op", "permisos"),
            ("id", &luis),
            ("permisos", "1"),
            ("p.presupuestos.ver", "5"),
        ],
    ) {
        let g = next.grant(next.by_login("luis@gestoria.example").unwrap());
        assert!(!g.can(M::Presupuestos, A::Ver));
    }
    // Ampliar el rol amplía el tope; al quitar la empresa, su gente deja de entrar.
    let c = done(
        &mut org,
        "ana",
        &[("op", "externa_quitar"), ("id", &p.id.to_string())],
    );
    for login in ["luis@gestoria.example", "marta@gmail.com"] {
        assert!(
            c.effects.kill.contains(login) && c.effects.wipe.contains(login),
            "{login}"
        );
        assert_eq!(org.by_login(login).unwrap().status, Status::Suspended);
    }
    assert!(org.role(&p.role).unwrap().archived);
    refused(
        &org,
        "bruno",
        &alta("nuevo@gestoria.example"),
        "Solo pueden entrar",
    );
}
#[test]
fn las_direcciones_de_fuera_no_se_mezclan_con_las_de_casa() {
    let mut org = company();
    let p = gestoria(&mut org);
    let new = |a: &'static str| {
        [
            ("op", "externa_crear"),
            ("nombre", "Otra"),
            ("direcciones", a),
            ("p.documentos.ver", "1"),
            ("p.contactos.ver", "1"),
        ]
    };
    refused(&org, "ana", &new("gmail.com"), "Cualquiera puede tener");
    refused(&org, "ana", &new("demo.example"), "de tu empresa");
    refused(&org, "ana", &new("gestoria.example"), "ya está en");
    refused(&org, "ana", &new(""), "al menos un dominio");
    refused(
        &org,
        "ana",
        &[
            ("op", "externa_crear"),
            ("nombre", "Otra"),
            ("direcciones", "x.example"),
        ],
        "al menos un módulo",
    );
    // Quien administra no pasa a ser de fuera por su correo.
    denied(&org, "ana", &new("bruno@demo.example"), "cámbiaselo antes");
    // Quien ya tenía cuenta con ese correo pasa a entrar con el tope.
    done(&mut org, "ana", &new("carlos@demo.example"));
    let carlos = org.grant(org.by_login("carlos@demo.example").unwrap());
    assert!(!carlos.can(M::Contactos, A::Editar) && carlos.can(M::Contactos, A::Ver));
    // Y mientras tenga gente, no se le quitan las direcciones con las que entra.
    done(&mut org, "bruno", &alta("luis@gestoria.example"));
    let f = [
        ("op", "externa_guardar"),
        ("id", &p.id.to_string()),
        ("nombre", "Gestoría Ríos"),
        ("direcciones", "marta@gmail.com"),
    ];
    refused(&org, "ana", &f, "Archiva antes");
}
#[test]
fn el_enlace_de_la_contrasena_no_corta_nada() {
    let mut org = company();
    let laura = id(&org, "laura").to_string();
    denied(
        &org,
        "carlos",
        &[("op", "contrasena"), ("id", &laura)],
        "Seguridad",
    );
    let c = done(&mut org, "bruno", &[("op", "contrasena"), ("id", &laura)]);
    assert!(c.outcome.links[0].1.starts_with("/crm/unirse/"));
    assert!(c.effects.kill.is_empty() && c.effects.wipe.is_empty() && c.effects.revoke.is_empty());
    assert_eq!(
        org.by_login("laura@demo.example").unwrap().status,
        Status::Active
    );
    assert_eq!(org.invites.last().unwrap().kind, InviteKind::Password);
    // Un administrador no puede sacarle un enlace a quien es propietario.
    let ana = id(&org, "ana").to_string();
    assert!(act(&org, "bruno", true, &[("op", "contrasena"), ("id", &ana)]).is_err());
}
/// Por internet el enlace le sirve a cualquiera que lo tenga: dárselo otra vez a quien ya ha entrado
/// pide el permiso de seguridad, como restablecerle el acceso.
#[test]
fn por_internet_un_enlace_para_quien_ya_ha_entrado_pide_seguridad() {
    let mut org = company();
    let laura = id(&org, "laura").to_string();
    done(
        &mut org,
        "ana",
        &[
            ("op", "permisos"),
            ("id", &laura),
            ("p.usuarios.ver", "5"),
            ("p.usuarios.crear", "5"),
            ("p.usuarios.archivar", "5"),
            ("p.usuarios.restaurar", "5"),
        ],
    );
    let over = |org: &Org, who: &str, op: &str, id: u64| {
        let g = org.grant(org.by_login(&format!("{who}@demo.example")).unwrap());
        let cx = Ctx {
            g: &g,
            now: NOW,
            elevated: true,
            private: false,
        };
        plan(org, &cx, &fields(&[("op", op), ("id", &id.to_string())]))
    };
    let carlos = id(&org, "carlos");
    for seen in [0, NOW - 60] {
        org.users
            .iter_mut()
            .find(|u| u.id == carlos)
            .unwrap()
            .last_seen = seen;
        let (shut, _) = over(&org, "laura", "suspender", carlos).ok().unwrap();
        let (back, _) = over(&shut, "bruno", "reactivar", carlos).ok().unwrap();
        for (org, op) in [(&shut, "reactivar"), (&back, "invitar")] {
            match over(org, "laura", op, carlos) {
                Ok((_, c)) => assert!(seen == 0 && c.outcome.links.len() == 1, "{op}"),
                Err(Fail::Denied(t)) => assert!(seen > 0 && t.contains("Seguridad"), "{op}: {t}"),
                Err(e) => panic!("{op}: {}", e.text()),
            }
            // En la red privada solo le sirve a esa persona: basta con lo de siempre.
            let f = [("op", op), ("id", &carlos.to_string()[..])];
            assert!(act(org, "laura", true, &f).is_ok(), "{op}");
        }
    }
}
#[test]
fn los_enlaces_gastados_se_olvidan_menos_los_del_servidor() {
    let mut org = company();
    let carlos = id(&org, "carlos").to_string();
    let old = |kind| Invite {
        hash: "servidor".into(),
        expires: NOW - 1,
        used: NOW - 2,
        kind,
        ..Default::default()
    };
    org.invites.push(old(InviteKind::Root));
    for _ in 0..450 {
        org.invites.push(old(InviteKind::Join));
    }
    done(&mut org, "bruno", &[("op", "suspender"), ("id", &carlos)]);
    done(&mut org, "bruno", &[("op", "reactivar"), ("id", &carlos)]);
    assert_eq!(org.invites.len(), 400);
    assert_eq!(org.invites[0].kind, InviteKind::Root);
    assert!(org.invites.last().unwrap().open(NOW));
}

// ── La propiedad de la instalación ──

#[test]
fn la_propiedad_de_la_instalacion_se_cede_sin_dejar_a_nadie_fuera() {
    let mut org = company();
    let to = |org: &Org, name: &str| {
        let id = id(org, name).to_string();
        vec![
            ("op".to_owned(), "ceder".to_owned()),
            ("confirmar".to_owned(), "si".to_owned()),
            ("id".to_owned(), id),
        ]
    };
    let give = |org: &Org, who: &str, f: &[(String, String)], elevated: bool| {
        let f: Vec<(&str, &str)> = f.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        act(org, who, elevated, &f)
    };
    let carlos = to(&org, "carlos");
    assert!(matches!(
        give(&org, "ana", &carlos, false),
        Err(Fail::Verify)
    ));
    // Ni un administrador se la queda, ni se le da a quien no ha entrado nunca.
    assert!(matches!(
        give(&org, "bruno", &to(&org, "bruno"), true),
        Err(Fail::Denied(_))
    ));
    assert!(
        matches!(give(&org, "ana", &carlos, true), Err(Fail::Invalid(t)) if t.contains("ya entra"))
    );
    for u in org.users.iter_mut() {
        u.last_seen = NOW
    }
    assert!(
        matches!(give(&org, "ana", &carlos[..1], true), Err(Fail::Invalid(t)) if t.contains("Confirma"))
    );
    let mine = to(&org, "ana");
    assert!(
        matches!(give(&org, "ana", &mine, true), Err(Fail::Invalid(t)) if t.contains("ya es tuya"))
    );
    // Si las listas dejan fuera a quien la cede, primero se arregla eso.
    let mut closed = org.clone();
    let id_carlos = id(&org, "carlos");
    let away = |u: &mut User| u.login = "carlos@otra.example".into();
    closed
        .users
        .iter_mut()
        .filter(|u| u.id == id_carlos)
        .for_each(away);
    closed.entry.domains = vec!["otra.example".into()];
    let f = [
        ("op", "ceder"),
        ("confirmar", "si"),
        ("id", &carlos[2].1[..]),
    ];
    refused(&closed, "ana", &f, "te quedarías fuera");
    // A quien está suspendido o es de fuera, tampoco.
    let mut off = org.clone();
    set(&mut off, id_carlos, Status::Suspended);
    refused(&off, "ana", &f, "ya entra");

    let (after, c) = give(&org, "ana", &carlos, true).unwrap_or_else(|e| panic!("{}", e.text()));
    assert_eq!(after.root, "carlos@demo.example");
    assert!(after.by_login(&after.root).unwrap().role == OWNER && after.owners() == 2);
    assert!(c.effects == Effects::default() && !c.drafts.is_empty());
    // Quien la tiene ahora queda protegido; quien la tenía, ya no.
    let ana = id(&after, "ana").to_string();
    let off = |id: &str| {
        vec![
            ("op".to_owned(), "suspender".to_owned()),
            ("id".to_owned(), id.to_owned()),
        ]
    };
    assert!(
        matches!(give(&after, "ana", &off(&carlos[2].1), true), Err(Fail::Denied(t)) if t.contains("protegidos"))
    );
    assert!(give(&after, "carlos", &off(&ana), true).is_ok());
    assert!(matches!(
        give(&after, "ana", &carlos, true),
        Err(Fail::Denied(_))
    ));
}
fn set(org: &mut Org, id: u64, to: Status) {
    for u in org.users.iter_mut().filter(|u| u.id == id) {
        u.status = to
    }
}

// ── Reglas que no rompe ninguna secuencia ──

const OPS: [Op; 30] = [
    Op::Handover,
    Op::Create,
    Op::Edit,
    Op::Role,
    Op::Permissions,
    Op::Copy,
    Op::Suspend,
    Op::Archive,
    Op::Reactivate,
    Op::Invite,
    Op::Revoke,
    Op::Reset,
    Op::Sessions,
    Op::Reassign,
    Op::Bulk,
    Op::RoleCreate,
    Op::RoleCopy,
    Op::RoleSave,
    Op::RoleFactory,
    Op::RoleArchive,
    Op::RoleRestore,
    Op::GroupCreate,
    Op::GroupSave,
    Op::GroupDelete,
    Op::Reject,
    Op::Password,
    Op::Domains,
    Op::PartnerCreate,
    Op::PartnerSave,
    Op::PartnerDelete,
];
const PARTNER_OPS: [Op; 2] = [Op::PartnerSave, Op::PartnerDelete];
/// Generador fijo: el mismo recorrido en cada ejecución.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn pick<T: Clone>(&mut self, v: &[T]) -> T {
        v[self.roll(v.len())].clone()
    }
}
fn random(org: &Org, d: &mut Dice, n: usize) -> Fields {
    let user = |d: &mut Dice| d.pick(&org.users).id.to_string();
    let group = |d: &mut Dice| {
        if org.groups.is_empty() || d.roll(4) == 0 {
            "0".to_owned()
        } else {
            d.pick(&org.groups).id.to_string()
        }
    };
    let op = d.pick(&OPS);
    let mut f: Vec<(String, String)> = vec![op.field()];
    let mut add = |k: &str, v: String| f.push((k.into(), v));
    let target = match op.about() {
        About::Role => d.pick(&org.roles).id,
        About::Group => group(d),
        About::Person if op == Op::Revoke && !org.invites.is_empty() => {
            d.pick(&org.invites).id.to_string()
        }
        About::Person if PARTNER_OPS.contains(&op) && !org.entry.partners.is_empty() => {
            d.pick(&org.entry.partners).id.to_string()
        }
        About::Person => user(d),
    };
    add("id", target);
    let place = d.pick(&["demo", "demo", "otra", "gestoria", "asesoria"]);
    add("login", format!("p{n}@{place}.example"));
    add(
        "dominios",
        d.pick(&["", "demo.example", "demo.example\notra.example"])
            .into(),
    );
    let one = d.pick(&org.users).login;
    add(
        "direcciones",
        d.pick(&["gestoria.example", "asesoria.example otra.example", &one])
            .to_string(),
    );
    add("nombre", format!("N{n}"));
    add("rol", d.pick(&org.roles).id);
    add("base", d.pick(&org.roles).id);
    add("origen", user(d));
    add("destino", user(d));
    add(
        "tipo",
        d.pick(&["clientes", "leads", "departamento", "equipo"])
            .into(),
    );
    add("padre", group(d));
    add("equipo", group(d));
    add("departamento", group(d));
    add("confirmar", "si".into());
    add(
        "accion",
        d.pick(&["suspender", "reactivar", "archivar", "rol", "equipo"])
            .into(),
    );
    if d.roll(2) == 0 {
        add("modo", "activar".into());
        add("responsable", user(d));
        add("organizacion", "1".into());
        add("miembros", "1".into());
    }
    for _ in 0..d.roll(4) {
        add("ids", user(d));
        add("miembro", user(d));
    }
    for _ in 0..d.roll(6) {
        let (m, a) = (d.pick(&perms::MODULES), d.pick(&perms::ACTIONS));
        add(&format!("p.{}.{}", m.key(), a.key()), d.roll(6).to_string());
    }
    if d.roll(3) == 0 {
        let x = d.pick(&perms::FIELDS);
        add(
            &format!("c.{}", x.key()),
            d.pick(&["ocultar", "mostrar"]).into(),
        );
    }
    Fields(f)
}
fn check(before: &Org, after: &Org, g: &Grant, f: &Fields, c: &Change) {
    let op = f.op();
    let root = after
        .by_login(&after.root)
        .expect("quien tiene la propiedad sigue ahí");
    assert!(root.role == OWNER && root.status == Status::Active, "{f:?}");
    assert!(after.standing(root) == Status::Active, "{f:?}");
    // La propiedad de la instalación solo cambia de manos si la cede quien la tiene.
    assert!(
        before.root == after.root || op == Op::Handover && g.login == before.root,
        "{f:?}"
    );
    assert!(after.owners() > 0, "{f:?}");
    let mut ids: Vec<u64> = after.users.iter().map(|u| u.id).collect();
    ids.extend(after.groups.iter().map(|g| g.id));
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total, "identificadores repetidos: {f:?}");
    for u in &after.users {
        assert!(
            !after.reports(u.id).contains(&u.manager),
            "ciclo de responsables: {f:?}"
        );
        assert!(u.manager == 0 || after.user(u.manager).is_some(), "{f:?}");
        assert!(
            after
                .groups
                .iter()
                .filter(|g| g.kind == Kind::Dept && g.members.contains(&u.id))
                .count()
                <= 1,
            "dos departamentos: {f:?}"
        );
        assert!(u.role != OWNER || u.custom.is_empty(), "{f:?}");
        let (now, hidden) = after.effective(u);
        let old = before.user(u.id);
        let (was, was_hidden) = old.map_or((Cells::default(), 0), |o| before.effective(o));
        if !g.owner {
            // Nadie sin ser propietario cambia lo suyo a mejor, ni da lo que no tiene.
            let gained = was.missing(&now);
            if u.id == g.id {
                assert!(
                    gained.is_empty(),
                    "{} se amplía permisos con {f:?}",
                    g.login
                );
                assert!(was_hidden & !hidden == 0, "{f:?}");
            }
            if !gained.is_empty() {
                assert!(
                    g.cells.missing(&now).is_empty(),
                    "{} da de más con {f:?}",
                    g.login
                );
            }
            assert!(
                old.is_some_and(|o| o.role == OWNER) == (u.role == OWNER),
                "{f:?}"
            );
        }
        // Quien viene de una empresa de fuera no pasa nunca de lo que se le ha abierto.
        if let Place::Partner(p) = after.place(&u.login) {
            let top = lent(&after.role_cells(&p.role));
            assert!(
                top.missing(&now).is_empty(),
                "{} pasa del tope: {f:?}",
                u.login
            );
            assert!(after.role_hidden(&p.role) & !hidden == 0, "{f:?}");
            let r = after.role(&p.role).expect("su rol existe");
            assert!(!r.archived, "{f:?}");
            assert!(!after.grant(u).owner, "{f:?}");
        }
        let enters = |s: Status| matches!(s, Status::Active | Status::Pending);
        if old.is_some_and(|o| enters(before.standing(o))) && !enters(after.standing(u)) {
            assert!(
                c.effects.kill.contains(&u.login),
                "{op}: sigue dentro {f:?}"
            );
        }
        let was_in = old.is_some_and(|o| matches!(o.status, Status::Active | Status::Pending));
        if was_in && matches!(u.status, Status::Suspended | Status::Archived) {
            for set in [&c.effects.kill, &c.effects.wipe, &c.effects.revoke] {
                assert!(set.contains(&u.login), "{op}: sigue teniendo acceso {f:?}");
            }
        }
    }
    for x in &after.groups {
        assert!(
            x.parent == 0 || !after.subgroups(x.id).contains(&x.parent),
            "{f:?}"
        );
    }
    assert!(
        before == after || !c.drafts.is_empty(),
        "cambio sin dejar constancia: {f:?}"
    );
    let text = serde_json::to_string(after).unwrap();
    assert!(serde_json::from_str::<Org>(&text).unwrap() == *after);
}
#[test]
fn ninguna_secuencia_rompe_las_reglas() {
    let (mut good, mut seen) = (0, BTreeSet::new());
    for seed in 1..=12 {
        let mut d = Dice(0x9E37_79B9_7F4A_7C15 ^ (seed * 7919));
        let mut org = company();
        // Todos han entrado alguna vez: así también se puede ceder la propiedad.
        for u in org.users.iter_mut() {
            u.last_seen = NOW
        }
        for n in 0..700 {
            let live: Vec<User> = org
                .users
                .iter()
                .filter(|u| u.status == Status::Active)
                .cloned()
                .collect();
            let g = org.grant(&d.pick(&live));
            let f = random(&org, &mut d, n);
            let elevated = d.roll(5) > 0;
            let cx = Ctx {
                g: &g,
                now: NOW + n as i64,
                elevated,
                private: true,
            };
            if let Ok((next, c)) = plan(&org, &cx, &f) {
                assert!(elevated || !f.op().critical());
                check(&org, &next, &g, &f, &c);
                good += 1;
                seen.insert(f.op().text());
                org = next;
            }
        }
    }
    assert!(good > 1500, "el recorrido apenas cambia nada: {good}");
    assert!(
        seen.len() > 25,
        "faltan operaciones por ejercitar: {seen:?}"
    );
}
