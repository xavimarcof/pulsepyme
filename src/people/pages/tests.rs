//! Lo que las pantallas del equipo ofrecen a cada persona en sus desplegables y pasos.
use super::{wizard::step_fields, *};
use perms::{ALL, DEPT, MODULES, NONE, OWN, SHARED, TEAM};

const NOW: i64 = 1_790_000_000;

/// Ana es la propietaria; Bruno administra; Quique está archivado.
fn empresa() -> Org {
    let mut org = org::fresh();
    org.found("ana@demo.example", &org::Founder::default(), NOW);
    for (name, role, status) in [
        ("Bruno", "administrador", Status::Active),
        ("Quique", "comercial", Status::Archived),
    ] {
        let id = org.users.iter().map(|u| u.id).max().unwrap_or_default() + 1;
        org.users.push(User {
            id,
            login: format!("{}@demo.example", name.to_lowercase()),
            name: name.into(),
            role: role.into(),
            status,
            ..Default::default()
        });
    }
    org
}
fn quien(org: &Org, login: &str) -> Grant {
    let u = org.users.iter().find(|u| u.login == login).unwrap();
    let (cells, hidden) = org.effective(u);
    Grant {
        id: u.id,
        login: u.login.clone(),
        owner: u.role == perms::OWNER,
        cells,
        hidden,
        ..Default::default()
    }
}

#[test]
fn solo_un_propietario_puede_elegir_el_rol_de_propietario() {
    let org = empresa();
    let valor = format!("value='{}'", perms::OWNER);
    let ana = role_options(&org, "", &quien(&org, "ana@demo.example"));
    let bruno = role_options(&org, "", &quien(&org, "bruno@demo.example"));
    let hay = |html: &str| html.contains(&valor) || html.contains(&valor.replace('\'', ""));
    assert!(hay(&ana), "{ana}");
    assert!(!hay(&bruno), "{bruno}");
    assert!(bruno.contains("Comercial"));
}
#[test]
fn un_rol_archivado_solo_sale_a_quien_ya_lo_tiene() {
    let mut org = empresa();
    let rol = org.roles.iter_mut().find(|r| r.id == "marketing").unwrap();
    rol.archived = true;
    let nombre = rol.name.clone();
    let ana = quien(&org, "ana@demo.example");
    assert!(!role_options(&org, "comercial", &ana).contains(&nombre));
    assert!(role_options(&org, "marketing", &ana).contains(&nombre));
}
#[test]
fn las_personas_archivadas_no_se_ofrecen() {
    let org = empresa();
    let ana = org.users[0].id;
    let html = people_options(&org, 0, ana, "Nadie");
    assert!(html.contains("Nadie") && html.contains("Bruno"));
    assert!(!html.contains("Quique"));
    // Ni la propia persona cuando se elige a su responsable.
    assert!(!html.contains(&org.users[0].full()));
}
#[test]
fn cada_paso_del_alta_guarda_solo_lo_suyo() {
    let campos = [
        "nombre",
        "login",
        "rol",
        "equipo",
        "responsable",
        "o.contactos",
        "oi.cobros",
        "c.fiscal",
        "modo",
    ];
    let paso = |n| -> Vec<_> { campos.into_iter().filter(|c| step_fields(n, c)).collect() };
    assert_eq!(paso(1), ["nombre", "login"]);
    assert_eq!(paso(2), ["rol"]);
    assert_eq!(paso(3), ["equipo", "responsable"]);
    assert_eq!(paso(4), ["o.contactos", "oi.cobros", "c.fiscal"]);
    assert_eq!(paso(5), ["modo"]);
}
#[test]
fn el_guion_reconoce_los_cambios_en_bloque_que_piden_un_dato() {
    for change in [org::BulkChange::Role, org::BulkChange::Team] {
        assert!(
            SCRIPT.contains(&format!("act.value!=='{change}'")),
            "{change}"
        );
    }
}
/// Lo que mandaría un navegador sin tocar nada: cada desplegable y cada casilla marcada.
fn sin_tocar(html: &str) -> Fields {
    let mut out: Vec<(String, String)> = vec![];
    let mut menu = String::new();
    for tag in html.split('<') {
        let attr = |name: &str| {
            let rest = tag.split_once(&format!(" {name}='"))?.1;
            Some(rest.split('\'').next().unwrap_or_default().to_owned())
        };
        let kind = tag.split([' ', '>']).next().unwrap_or_default();
        let head = tag.split('>').next().unwrap_or_default();
        if kind == "select" {
            menu = attr("name").unwrap()
        } else if kind == "option" && head.ends_with(" selected") {
            out.push((menu.clone(), attr("value").unwrap()))
        } else if kind == "input" && head.contains(" checked") {
            out.push((attr("name").unwrap(), "on".into()))
        }
    }
    Fields(out)
}
fn pon(f: &mut Fields, campo: &str, valor: &str) {
    f.0.retain(|(k, _)| k != campo);
    f.0.push((campo.into(), valor.into()));
}
/// Números al azar, los mismos en cada ejecución.
struct Azar(u64);
impl Azar {
    fn hasta(&mut self, n: u64) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n) as u8
    }
    /// Una matriz con un alcance distinto en cada acción.
    fn matriz(&mut self) -> Cells {
        let mut c = Cells::default();
        for m in MODULES {
            let top = [NONE, OWN, TEAM, ALL, ALL, ALL][self.hasta(6) as usize];
            for (a, _) in m.info().acts {
                let n = if *a == A::Ver { top } else { self.hasta(6) };
                c.set(*m, *a, n)
            }
        }
        c
    }
    /// Ajustes en algunos módulos: alcances, denegaciones y lo mismo que ya da el rol.
    fn ajustes(&mut self, role: &Cells) -> org::Custom {
        let mut out = org::Custom::new();
        for m in MODULES {
            if self.hasta(2) == 0 {
                continue;
            }
            for (a, _) in m.info().acts {
                let n = match self.hasta(4) {
                    0 | 1 => continue,
                    2 => role.get(*m, *a),
                    _ => self.hasta(6),
                };
                let n = if m.info().scoped || n == NONE { n } else { ALL };
                let row = out.entry(m.key().to_owned()).or_default();
                row.insert(a.key().to_owned(), n);
            }
        }
        out
    }
}
/// Una persona con esos permisos de rol y esos ajustes.
fn persona(cells: &Cells, custom: org::Custom) -> (Org, User) {
    let mut org = empresa();
    let rol = org.roles.iter_mut().find(|r| r.id == "comercial").unwrap();
    rol.cells = cells.to_map();
    let u = User {
        role: "comercial".into(),
        custom,
        ..Default::default()
    };
    (org, u)
}
fn guardado(org: &Org, u: &User, f: &Fields) -> org::Custom {
    Fields(matrix::read_custom(f, &org.role_cells(&u.role), &u.custom).0).cells(true)
}
fn fila(m: M, celdas: &[(A, u8)]) -> org::Custom {
    let row = celdas.iter().map(|(a, n)| (a.key().to_owned(), *n));
    [(m.key().to_owned(), row.collect())].into()
}

#[test]
fn guardar_un_rol_sin_tocarlo_lo_deja_igual() {
    let mut azar = Azar(20_261_224);
    for n in 0..600 {
        let c = azar.matriz().normalized();
        let f = sin_tocar(&grid::editor(&c, 0));
        let (hecho, anadido) = matrix::complete(&f, &matrix::read(&f, &c));
        assert_eq!(anadido, [], "{n}");
        assert_eq!(hecho, c, "{n}");
    }
}
#[test]
fn guardar_unos_ajustes_personales_sin_tocarlos_los_deja_igual() {
    let mut azar = Azar(6_022);
    let mut ajustes = 0;
    for n in 0..600 {
        let role = azar.matriz().normalized();
        let custom = azar.ajustes(&role);
        ajustes += custom.len();
        let (org, u) = persona(&role, custom);
        let f = sin_tocar(&grid::custom_editor(&org, &u, None));
        assert_eq!(guardado(&org, &u, &f), u.custom, "{n}");
    }
    assert!(ajustes > 5000, "{ajustes}");
}
#[test]
fn en_el_alta_volver_a_un_paso_no_cambia_lo_elegido() {
    let mut azar = Azar(1_618);
    for n in 0..300 {
        let role = azar.matriz().normalized();
        let (org, mut u) = persona(&role, Default::default());
        let mut f = sin_tocar(&grid::custom_editor(&org, &u, Some(&Fields::default())));
        for (k, v) in &mut f.0 {
            let elige: &[&str] = match k.split('.').next() {
                Some("o") => &["", "", "si", "no"],
                Some("ov" | "ow" | "oi") => &["", "", "1", "3", "5"],
                _ => continue,
            };
            *v = elige[azar.hasta(elige.len() as u64) as usize].into()
        }
        u.custom = guardado(&org, &u, &f);
        let otra = sin_tocar(&grid::custom_editor(&org, &u, Some(&f)));
        u.custom.clear();
        assert_eq!(guardado(&org, &u, &otra), guardado(&org, &u, &f), "{n}");
    }
}
#[test]
fn un_rol_puede_verlo_todo_con_sus_importes_y_trabajar_solo_lo_suyo() {
    let m = M::Oportunidades;
    let mut was = Cells::default();
    for (a, _) in m.info().acts {
        was.set(m, *a, OWN)
    }
    was.set(M::Contactos, A::Ver, ALL);
    let leer = |cambios: &[(&str, &str)]| {
        let mut f = sin_tocar(&grid::editor(&was, 0));
        for (campo, valor) in cambios {
            pon(&mut f, campo, valor)
        }
        let c = matrix::read(&f, &was);
        [A::Ver, A::Editar, A::Importes].map(|a| c.get(m, a))
    };
    let (v, w, i) = ("v.oportunidades", "w.oportunidades", "i.oportunidades");
    assert_eq!(leer(&[]), [OWN; 3]);
    // Ampliar «Ve» no amplía los importes: se eligen, y nunca pasan de ahí.
    assert_eq!(leer(&[(v, "5")]), [ALL, OWN, OWN]);
    assert_eq!(leer(&[(v, "5"), (i, "5")]), [ALL, OWN, ALL]);
    assert_eq!(leer(&[(v, "5"), (w, "5"), (i, "3")]), [ALL, ALL, TEAM]);
    assert_eq!(leer(&[(v, "3"), (i, "5")]), [TEAM, OWN, TEAM]);
}
#[test]
fn un_formulario_sin_ve_importes_de_los_lleva_con_las_acciones() {
    let was = Cells::default();
    let campos = |lista: &[(&str, &str)]| {
        let lista = lista.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        Fields(lista.collect())
    };
    let f = campos(&[
        ("a.presupuestos.ver", "on"),
        ("a.presupuestos.importes", "on"),
        ("v.presupuestos", "5"),
        ("w.presupuestos", "1"),
    ]);
    let c = matrix::read(&f, &was);
    assert_eq!(c.get(M::Presupuestos, A::Importes), OWN);
    let mut role = Cells::default();
    role.set(M::Contactos, A::Ver, ALL);
    for a in [A::Ver, A::Editar, A::Importes] {
        role.set(M::Presupuestos, a, OWN)
    }
    let (org, u) = persona(&role, Default::default());
    let c = guardado(&org, &u, &campos(&[("ow.presupuestos", "5")]));
    assert_eq!(
        c,
        fila(M::Presupuestos, &[(A::Editar, ALL), (A::Importes, ALL)])
    );
}
#[test]
fn los_importes_de_un_rol_no_se_amplian_solos() {
    // Módulo sin conceder: las casillas salen en blanco y los importes, con lo más corto.
    let was = Cells::default();
    let mut f = sin_tocar(&grid::editor(&was, 0));
    for a in ["ver", "crear"] {
        pon(&mut f, &format!("a.presupuestos.{a}"), "on")
    }
    let (c, added) = matrix::complete(&f, &matrix::read(&f, &was));
    assert!(added.contains(&(M::Presupuestos, A::Importes)));
    assert_eq!(c.get(M::Presupuestos, A::Ver), ALL);
    assert_eq!(c.get(M::Presupuestos, A::Importes), OWN);
    // Activar un grupo sin JavaScript es marcar sus casillas, con los alcances que se ven.
    let i = perms::GROUPS
        .iter()
        .position(|g| *g == "Comercial")
        .unwrap();
    pon(&mut f, "grupo", &format!("{i}:1"));
    let c = matrix::read(&f, &was);
    assert_eq!(c.get(M::Presupuestos, A::Editar), ALL);
    assert_eq!(c.get(M::Presupuestos, A::Importes), OWN);
    assert_eq!(c.get(M::Catalogo, A::Ver), ALL);
    assert_eq!(c.get(M::Cobros, A::Ver), NONE);
    pon(&mut f, "grupo", &format!("{i}:0"));
    assert_eq!(matrix::read(&f, &was), Cells::default());
}
#[test]
fn con_alcances_distintos_el_rol_solo_cambia_en_lo_que_se_toca() {
    let m = M::Proyectos;
    let mut was = Cells::default();
    for (a, n) in [(A::Ver, ALL), (A::Crear, DEPT), (A::Editar, SHARED)] {
        was.set(m, a, n)
    }
    let html = grid::editor(&was, 0);
    assert!(html.contains(">Según la acción</option>"));
    assert!(html.contains("Editar<small class=mxa>Suyos y compartidos</small>"));
    let leer = |campo: &str, valor: &str| {
        let mut f = sin_tocar(&html);
        pon(&mut f, campo, valor);
        let c = matrix::read(&f, &was);
        [A::Ver, A::Crear, A::Editar, A::Archivar].map(|a| c.get(m, a))
    };
    // Lo que se añade toma el alcance más corto; el selector, si se elige, vale para todas.
    let mas = "a.proyectos.archivar";
    assert_eq!(leer(mas, "on"), [ALL, DEPT, SHARED, SHARED]);
    assert_eq!(leer("w.proyectos", "3"), [ALL, TEAM, TEAM, NONE]);
    assert_eq!(leer("v.proyectos", "3"), [TEAM, TEAM, SHARED, NONE]);
}
#[test]
fn los_ajustes_personales_solo_cambian_en_lo_que_se_toca() {
    let m = M::Presupuestos;
    let mut role = Cells::default();
    role.set(M::Contactos, A::Ver, ALL);
    for (a, _) in m.info().acts {
        role.set(m, *a, OWN)
    }
    role.set(m, A::Exportar, NONE);
    // Como el rol, salvo editar y ver los importes, que son de toda la empresa.
    let mut antes = fila(
        m,
        &[(A::Editar, ALL), (A::Importes, ALL), (A::Aprobar, NONE)],
    );
    let (org, u) = persona(&role, antes.clone());
    let html = grid::custom_editor(&org, &u, None);
    let guardar = |cambios: &[(&str, &str)]| {
        let mut f = sin_tocar(&html);
        for (campo, valor) in cambios {
            pon(&mut f, campo, valor)
        }
        guardado(&org, &u, &f)
    };
    assert_eq!(guardar(&[]), antes);
    let fila_de = |c: &mut org::Custom, a: A, n: Option<u8>| {
        let row = c.get_mut(m.key()).unwrap();
        match n {
            Some(n) => row.insert(a.key().into(), n),
            None => row.remove(a.key()),
        };
    };
    // Volver al rol en una acción, y dar otra que el rol no da: la más corta de las que hay.
    fila_de(&mut antes, A::Editar, None);
    fila_de(&mut antes, A::Exportar, Some(OWN));
    assert_eq!(
        guardar(&[
            ("o.presupuestos.editar", ""),
            ("o.presupuestos.exportar", "si")
        ]),
        antes
    );
    // El selector, si se cambia, vale para todo lo que no está denegado.
    let hecho = guardar(&[("ow.presupuestos", "3")]);
    for (a, _) in m.info().acts {
        let espera = match a {
            A::Ver | A::Exportar => None,
            A::Aprobar => Some(NONE),
            A::Importes => Some(ALL),
            _ => Some(TEAM),
        };
        assert_eq!(
            hecho[m.key()].get(a.key()).copied(),
            espera,
            "{}",
            a.label()
        );
    }
    // «Ve importes de» no llega más lejos que «Ve».
    let hecho = guardar(&[("ov.presupuestos", "4"), ("oi.presupuestos", "5")]);
    assert_eq!(hecho[m.key()]["ver"], DEPT);
    assert_eq!(hecho[m.key()]["importes"], ALL, "no se ha tocado");
    let hecho = guardar(&[("ov.presupuestos", "4"), ("oi.presupuestos", "3")]);
    assert_eq!(hecho[m.key()]["importes"], TEAM);
}
#[test]
fn permitir_los_importes_a_una_persona_da_los_suyos_hasta_que_se_elija_mas() {
    let mut role = Cells::default();
    role.set(M::Contactos, A::Ver, ALL);
    for a in [A::Ver, A::Crear] {
        role.set(M::Oportunidades, a, ALL)
    }
    let (org, u) = persona(&role, Default::default());
    let mut f = sin_tocar(&grid::custom_editor(&org, &u, None));
    pon(&mut f, "o.oportunidades.importes", "si");
    let importes = |n| fila(M::Oportunidades, &[(A::Importes, n)]);
    assert_eq!(guardado(&org, &u, &f), importes(OWN));
    pon(&mut f, "oi.oportunidades", "5");
    assert_eq!(guardado(&org, &u, &f), importes(ALL));
}
#[test]
fn lo_que_se_permite_sin_decir_su_alcance_toma_el_mas_corto() {
    let guardar = |role: &Cells, custom: org::Custom, cambios: &[(&str, &str)]| {
        let (org, u) = persona(role, custom);
        let mut f = sin_tocar(&grid::custom_editor(&org, &u, None));
        for (campo, valor) in cambios {
            pon(&mut f, campo, valor)
        }
        guardado(&org, &u, &f)
    };
    let mut role = Cells::default();
    role.set(M::Contactos, A::Ver, ALL);
    let (m, si) = (M::Oportunidades, ("o.oportunidades.editar", "si"));
    for a in [A::Ver, A::Importes] {
        role.set(m, a, ALL)
    }
    // El rol no da ninguna acción: lo suyo, aunque vea toda la empresa y sus importes.
    assert_eq!(
        guardar(&role, Default::default(), &[si]),
        fila(m, &[(A::Editar, OWN)])
    );
    let suyos = fila(m, &[(A::Importes, OWN)]);
    let ambos = fila(m, &[(A::Editar, OWN), (A::Importes, OWN)]);
    assert_eq!(guardar(&role, suyos.clone(), &[si]), ambos);
    let elegido = guardar(&role, suyos, &[si, ("ow.oportunidades", "5")]);
    assert_eq!(elegido[m.key()]["editar"], ALL);
    // El rol da otras: la más corta, y nunca más lejos que «Ve».
    let (m, si) = (M::Proyectos, ("o.proyectos.archivar", "si"));
    for (a, n) in [(A::Ver, ALL), (A::Crear, ALL), (A::Editar, TEAM)] {
        role.set(m, a, n)
    }
    assert_eq!(
        guardar(&role, Default::default(), &[si]),
        fila(m, &[(A::Archivar, TEAM)])
    );
    assert_eq!(
        guardar(&role, Default::default(), &[si, ("ov.proyectos", "1")]),
        fila(m, &[(A::Ver, OWN), (A::Archivar, OWN)])
    );
}
#[test]
fn volver_a_como_el_rol_retira_el_alcance_de_lo_que_el_rol_no_da() {
    let m = M::Contactos;
    let mut role = Cells::default();
    for (a, n) in [(A::Ver, TEAM), (A::Editar, SHARED), (A::Archivar, TEAM)] {
        role.set(m, a, n)
    }
    let todo = [A::Ver, A::Editar, A::Archivar, A::Asignar].map(|a| (a, ALL));
    let guardar = |role: &Cells, cambios: &[&str]| {
        let (org, u) = persona(role, fila(m, &todo));
        let mut f = sin_tocar(&grid::custom_editor(&org, &u, None));
        for campo in cambios {
            pon(&mut f, campo, "")
        }
        guardado(&org, &u, &f)
    };
    let asignar = |n| (A::Asignar, n);
    let (ov, ow) = ("ov.contactos", "ow.contactos");
    assert_eq!(guardar(&role, &[]), fila(m, &todo));
    assert_eq!(guardar(&role, &[ov, ow]), fila(m, &[asignar(SHARED)]));
    assert_eq!(
        guardar(&role, &[ow]),
        fila(m, &[(A::Ver, ALL), asignar(SHARED)])
    );
    // Solo «Ve»: las acciones siguen como estaban.
    assert_eq!(guardar(&role, &[ov]), fila(m, &todo[1..]));
    let mut solo_ver = Cells::default();
    solo_ver.set(m, A::Ver, ALL);
    // El rol no da ninguna: lo que se había permitido queda en lo suyo.
    let espera = [A::Editar, A::Archivar, A::Asignar].map(|a| (a, OWN));
    assert_eq!(guardar(&solo_ver, &[ov, ow]), fila(m, &espera));
}
#[test]
fn un_rol_que_solo_ve_sus_importes_no_amplia_lo_que_se_le_marca() {
    let m = M::Oportunidades;
    let leer = |importes: u8| {
        let mut was = Cells::default();
        for (m, a, n) in [
            (M::Contactos, A::Ver, ALL),
            (m, A::Ver, ALL),
            (m, A::Importes, importes),
        ] {
            was.set(m, a, n)
        }
        let mut f = sin_tocar(&grid::editor(&was, 0));
        pon(&mut f, "a.oportunidades.editar", "on");
        let c = matrix::read(&f, &was);
        [A::Ver, A::Editar, A::Importes].map(|a| c.get(m, a))
    };
    assert_eq!(leer(OWN), [ALL, OWN, OWN]);
    assert_eq!(leer(DEPT), [ALL, DEPT, DEPT]);
    assert_eq!(leer(ALL), [ALL; 3]);
}
#[test]
fn el_alcance_elegido_que_no_se_guarda_se_dice() {
    let mut role = Cells::default();
    role.set(M::Contactos, A::Ver, ALL);
    for a in [A::Ver, A::Editar, A::Importes] {
        role.set(M::Presupuestos, a, OWN)
    }
    role.set(M::Facturacion, A::Ver, ALL);
    let (org, u) = persona(&role, Default::default());
    let html = grid::custom_editor(&org, &u, None);
    // El tope de «Como el rol», para el navegador.
    assert!(html.contains("<select name='ov.presupuestos' data-top=1>"));
    assert!(html.contains("<select name='ov.facturacion' data-top=5>"));
    assert!(html.contains("<select name='ov.cobros' data-top=1>"));
    assert!(!grid::editor(&role, 0).contains("data-top"));
    let aviso = |cambios: &[(&str, &str)]| {
        let mut f = sin_tocar(&html);
        for (campo, valor) in cambios {
            pon(&mut f, campo, valor)
        }
        matrix::read_custom(&f, &role, &u.custom).1
    };
    let (ov, oi, factura) = ("ov.presupuestos", "oi.presupuestos", "oi.facturacion");
    let corto =
        " Solo llega a «solo los suyos», como «Presupuestos · Ver»: Presupuestos · Importes.";
    assert_eq!(aviso(&[(oi, "5")]), corto);
    assert_eq!(
        aviso(&[(ov, "3"), (oi, "5")]),
        corto.replace("solo los suyos", "su equipo")
    );
    let falta = " Sin efecto, porque falta la acción a la que se aplica: ";
    assert_eq!(
        aviso(&[(factura, "5"), ("ow.facturacion", "5")]),
        format!("{falta}Facturación · Actúa sobre, Facturación · Ve importes de.")
    );
    assert_eq!(aviso(&[("ov.cobros", "5")]), format!("{falta}Cobros · Ve."));
    // Lo que sí se guarda, y lo que no se toca, no necesita nada.
    for bien in [
        &[][..],
        &[(oi, "1")],
        &[(ov, "5"), (oi, "5")],
        &[("ow.presupuestos", "5")],
        &[(factura, "5"), ("o.facturacion.importes", "si")],
    ] {
        assert_eq!(aviso(bien), "", "{bien:?}");
    }
}
#[test]
fn al_abrir_unos_permisos_que_hoy_no_se_aplican_se_dice() {
    let mut role = Cells::default();
    for m in [M::Contactos, M::Presupuestos] {
        role.set(m, A::Ver, ALL)
    }
    let (mut org, mut u) = persona(&role, Default::default());
    assert_eq!(org.role_trimmed("comercial"), "");
    assert!(!grid::custom_editor(&org, &u, None).contains("note warn"));
    let falta = "Sin efecto, porque falta «Presupuestos · Importes»: Presupuestos · Editar.";
    u.custom = fila(M::Presupuestos, &[(A::Editar, OWN)]);
    assert!(grid::custom_editor(&org, &u, None).contains(falta));
    role.set(M::Presupuestos, A::Editar, OWN);
    let rol = org.roles.iter_mut().find(|r| r.id == "comercial").unwrap();
    rol.cells = role.to_map();
    assert!(grid::trimmed_note(&org.role_trimmed("comercial")).contains(falta));
    assert_eq!(org.role_trimmed(perms::ADMIN), "");
}
#[test]
fn quien_no_cambia_un_rol_lee_lo_que_permite_sin_casillas() {
    let mut cells = Cells::default();
    cells.set(M::Contactos, A::Ver, OWN);
    cells.set(M::Contactos, A::Editar, OWN);
    cells.set(M::Mando, A::Ver, ALL);
    let html = grid::plain(&cells, perms::Field::Notas.bit());
    assert!(html.contains("<b>Contactos</b>") && html.contains("Ver · Editar"));
    assert!(html.contains("<b>Centro de mando</b>") && !html.contains("<b>Cobros</b>"));
    assert!(html.contains(&format!(
        "No ve estos datos: {}.",
        perms::Field::Notas.label().to_lowercase()
    )));
    assert!(!html.contains("<input") && !html.contains("<select") && !html.contains("disabled"));
}
