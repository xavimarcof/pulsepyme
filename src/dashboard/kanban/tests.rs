//! Reglas de los proyectos: permisos, revisión, columnas, tareas encadenadas y límites.
use super::{
    ops::{Edit, ProjectOp},
    pages::detail::duration,
    *,
};
use chrono::Days;
use team::{Principal, USER};

const BAD: StatusCode = StatusCode::BAD_REQUEST;
const DENY: StatusCode = StatusCode::FORBIDDEN;
const STALE: StatusCode = StatusCode::CONFLICT;
/// Aplica un cambio y, si no se admite, da el código con el que contesta la pantalla.
fn apply(d: &Database, e: Edit) -> Result<String, StatusCode> {
    Ok(ops::apply(d, e)?)
}
fn db() -> Database {
    let d = Database::builder()
        .create_with_backend(redb::backends::InMemoryBackend::new())
        .unwrap();
    let tx = d.begin_write().unwrap();
    tx.open_table(TABLE).unwrap();
    tx.open_table(SETTINGS).unwrap();
    tx.commit().unwrap();
    d
}
fn como<T>(login: &str, rol: &str, f: impl FnOnce() -> T) -> T {
    USER.sync_scope(Principal::role(login, rol), f)
}
fn ana<T>(f: impl FnOnce() -> T) -> T {
    como("ana", perms::OWNER, f)
}
fn proyecto() -> Edit {
    Edit {
        op: ProjectOp::Create,
        title: "Web nueva".into(),
        due: "2030-02-01".into(),
        start: "2030-01-01".into(),
        ..Default::default()
    }
}
/// Crea un proyecto como la propietaria y devuelve su clave.
fn crear(d: &Database, e: Edit) -> String {
    let destino = ana(|| apply(d, e)).unwrap();
    destino.split_once("?open=").unwrap().1.to_owned()
}
fn ver<T>(d: &Database, key: &str, f: impl FnOnce(&Project) -> T) -> T {
    f(&read(d).unwrap().projects[key])
}
/// Aplica una operación con la revisión vigente.
fn hacer(d: &Database, key: &str, e: Edit) -> Result<String, StatusCode> {
    let rev = ver(d, key, |p| p.log.len());
    apply(
        d,
        Edit {
            key: key.into(),
            rev,
            ..e
        },
    )
}
fn op(op: ProjectOp) -> Edit {
    Edit {
        op,
        ..Default::default()
    }
}
fn nota(texto: &str) -> Edit {
    Edit {
        text: texto.into(),
        ..op(ProjectOp::Comment)
    }
}
fn tarea(texto: &str, de: &str) -> Edit {
    Edit {
        task: texto.into(),
        parent: de.into(),
        ..op(ProjectOp::Task)
    }
}
fn marcar(i: usize) -> Edit {
    Edit {
        toggle: Some(i),
        ..op(ProjectOp::Task)
    }
}
fn columnas(t: &str) -> Edit {
    Edit {
        labels: t.into(),
        ..op(ProjectOp::Columns)
    }
}

#[test]
fn crear_y_editar_validan_lo_mismo() {
    let d = db();
    let malos: [fn(&mut Edit); 9] = [
        |e| e.title = "  ".into(),
        |e| e.title = "x".repeat(141),
        |e| e.tag = "x".repeat(33),
        |e| e.priority = 4,
        |e| e.phase = 4,
        |e| e.brief = "x".repeat(3001),
        |e| e.due = "2030-02-30".into(),
        |e| e.start = "1/2/2030".into(),
        |e| e.start = "2030-02-02".into(),
    ];
    let key = crear(&d, proyecto());
    for romper in malos {
        let mut e = proyecto();
        romper(&mut e);
        assert_eq!(ana(|| apply(&d, e)), Err(BAD));
        let mut e = proyecto();
        romper(&mut e);
        e.op = ProjectOp::Edit;
        assert_eq!(ana(|| hacer(&d, &key, e)), Err(BAD));
    }
    assert_eq!(read(&d).unwrap().projects.len(), 1);
    ver(&d, &key, |p| {
        assert_eq!((p.title.as_str(), p.log.len()), ("Web nueva", 1));
        assert!(p.log[0].ends_with("· ana · Creado · Pendiente · Normal · 2030-02-01"));
    });
}
#[test]
fn un_formulario_sin_operacion_mueve_la_tarjeta() {
    let leer = |json| serde_json::from_str::<Edit>(json).unwrap().op;
    assert_eq!(leer("{}"), ProjectOp::Plan);
    assert_eq!(leer(r#"{"op":""}"#), ProjectOp::Plan);
    // Una que no existe no se confunde con la vacía, aunque las dos se escriban igual.
    assert_eq!(leer(r#"{"op":"inventada"}"#), ProjectOp::Unknown);
    let d = db();
    let key = crear(&d, proyecto());
    let mover = Edit {
        phase: 2,
        ..op(ProjectOp::Plan)
    };
    ana(|| hacer(&d, &key, mover)).unwrap();
    ver(&d, &key, |p| assert_eq!((p.phase, p.tasks.len()), (2, 0)));
}
#[test]
fn una_revision_antigua_no_pisa_los_cambios() {
    let d = db();
    let key = crear(&d, proyecto());
    let viejo = || Edit {
        key: key.clone(),
        rev: 1,
        ..nota("Hola")
    };
    ana(|| apply(&d, viejo())).unwrap();
    assert_eq!(ana(|| apply(&d, viejo())), Err(STALE));
    ver(&d, &key, |p| assert_eq!(p.log.len(), 2));
}
#[test]
fn un_proyecto_archivado_solo_se_puede_reactivar() {
    let d = db();
    let key = crear(&d, proyecto());
    ana(|| {
        hacer(&d, &key, op(ProjectOp::Archive)).unwrap();
        assert_eq!(hacer(&d, &key, nota("Hola")), Err(STALE));
        hacer(&d, &key, op(ProjectOp::Restore)).unwrap();
        hacer(&d, &key, nota("Hola")).unwrap();
    });
}
#[test]
fn no_se_da_por_hecho_con_tareas_pendientes() {
    let d = db();
    let key = crear(&d, proyecto());
    let a_hecho = || Edit {
        phase: 3,
        ..op(ProjectOp::Move)
    };
    ana(|| {
        hacer(&d, &key, tarea("Diseño", "")).unwrap();
        assert_eq!(hacer(&d, &key, a_hecho()), Err(STALE));
        hacer(&d, &key, marcar(0)).unwrap();
        hacer(&d, &key, a_hecho()).unwrap();
        // Reabrir una tarea devuelve el proyecto a «En curso».
        hacer(&d, &key, marcar(0)).unwrap();
    });
    ver(&d, &key, |p| {
        assert_eq!((p.phase, p.tasks[0].1), (1, false))
    });
}
#[test]
fn las_subtareas_mandan_sobre_la_principal() {
    let d = db();
    let key = crear(&d, proyecto());
    ana(|| {
        hacer(&d, &key, tarea("Fotos", "")).unwrap();
        hacer(&d, &key, tarea("Encuadres", "0")).unwrap();
        // Solo hay un nivel, y la tarea principal tiene que existir.
        for padre in ["1", "7", "x"] {
            assert_eq!(hacer(&d, &key, tarea("Otra", padre)), Err(BAD));
        }
        assert_eq!(hacer(&d, &key, marcar(0)), Err(STALE));
        hacer(&d, &key, marcar(1)).unwrap();
        hacer(&d, &key, marcar(0)).unwrap();
        // Reabrir la subtarea reabre la principal; añadir otra, también.
        hacer(&d, &key, marcar(1)).unwrap();
        ver(&d, &key, |p| assert!(!p.tasks[0].1 && !p.tasks[1].1));
        hacer(&d, &key, marcar(1)).unwrap();
        hacer(&d, &key, marcar(0)).unwrap();
        hacer(&d, &key, tarea("Retoque", "0")).unwrap();
        ver(&d, &key, |p| assert!(!p.tasks[0].1));
        assert_eq!(hacer(&d, &key, marcar(9)), Err(BAD));
    });
}
#[test]
fn horas_enlaces_y_comentarios_tienen_limites() {
    let d = db();
    let key = crear(&d, proyecto());
    let horas = |minutes| Edit {
        minutes,
        ..op(ProjectOp::Time)
    };
    let enlace = |url: &str| Edit {
        text: "Maqueta".into(),
        url: url.into(),
        ..op(ProjectOp::Link)
    };
    ana(|| {
        for m in [0, 1441] {
            assert_eq!(hacer(&d, &key, horas(m)), Err(BAD));
        }
        hacer(&d, &key, horas(90)).unwrap();
        hacer(&d, &key, horas(1440)).unwrap();
        for url in [
            "http://a.example",
            "javascript:alert(1)",
            "https://yo:clave@a.example",
            "https://",
            "",
        ] {
            assert_eq!(hacer(&d, &key, enlace(url)), Err(BAD), "{url}");
        }
        hacer(&d, &key, enlace("https://a.example/x")).unwrap();
        let quitar = |remove| Edit {
            remove,
            ..op(ProjectOp::Unlink)
        };
        assert_eq!(hacer(&d, &key, quitar(1)), Err(BAD));
        hacer(&d, &key, quitar(0)).unwrap();
        for t in [" ", &"x".repeat(1001), "a\nb"] {
            assert_eq!(hacer(&d, &key, nota(t)), Err(BAD));
        }
        assert_eq!(hacer(&d, &key, op(ProjectOp::Unknown)), Err(BAD));
    });
    ver(&d, &key, |p| {
        assert_eq!((p.minutes, p.links.len()), (1530, 0));
        assert_eq!(duration(p.minutes), "25 h 30 min");
    });
}
#[test]
fn las_columnas_no_dejan_proyectos_sin_sitio() {
    let d = db();
    ana(|| {
        for t in [
            "A\nB\nC",
            "A\nB\nC\nD\nE\nF\nG\nH",
            "A\nB\nC\na",
            "A\nB\nC\nEsta columna tiene un nombre larguísimo",
        ] {
            assert_eq!(apply(&d, columnas(t)), Err(BAD), "{t}");
        }
        apply(
            &d,
            columnas(" Idea \n\nHaciendo\nRevisión\nHecho\nEn pausa\n"),
        )
        .unwrap();
    });
    assert_eq!(
        columns(&read(&d).unwrap()),
        ["Idea", "Haciendo", "Revisión", "Hecho", "En pausa"]
    );
    // La cuarta es siempre la de terminados, y se pinta al final.
    assert_eq!(order(5).collect::<Vec<_>>(), [0, 1, 2, 4, 3]);
    crear(
        &d,
        Edit {
            phase: 4,
            ..proyecto()
        },
    );
    assert_eq!(ana(|| apply(&d, columnas("A\nB\nC\nD"))), Err(BAD));
}
#[test]
fn cada_perfil_solo_alcanza_a_sus_proyectos() {
    let d = db();
    let key = crear(&d, proyecto());
    // Un comercial no ve los proyectos internos de otros: ni los lee ni los toca.
    como("carlos", perms::SALES, || {
        let (s, vacio) = (read(&d).unwrap(), Project::default());
        assert!(items(&s, &[], &vacio).is_empty());
        for e in [
            nota("Hola"),
            op(ProjectOp::Archive),
            op(ProjectOp::Cost),
            tarea("Una", ""),
            columnas("A\nB\nC\nD"),
        ] {
            let nombre = e.op;
            assert_eq!(hacer(&d, &key, e), Err(DENY), "{nombre}");
        }
    });
    // Una clave que no existe se responde igual que una ajena: no revela cuáles hay.
    let ajena = Edit {
        key: "K-0000000000000000".into(),
        ..nota("Hola")
    };
    assert_eq!(ana(|| apply(&d, ajena)), Err(DENY));
    ver(&d, &key, |p| assert_eq!(p.log.len(), 1));
}
#[test]
fn los_costes_solo_de_los_proyectos_a_los_que_llegan_los_importes() {
    use perms::{A, M};
    let d = db();
    let costes = |rate: &str| Edit {
        rate: rate.into(),
        budget: "500".into(),
        ..op(ProjectOp::Cost)
    };
    let claves = ["carlos", "laura"].map(|quien| {
        let key = crear(&d, proyecto());
        let mut s = read(&d).unwrap();
        s.projects.get_mut(&key).unwrap().assigned = quien.into();
        save(&d, &s).unwrap();
        ana(|| hacer(&d, &key, costes("40"))).unwrap();
        key
    });
    let mut cells = perms::Cells::default();
    for a in [A::Ver, A::Editar, A::Exportar] {
        cells.set(M::Proyectos, a, perms::ALL)
    }
    let quien = |importes| {
        let mut cells = cells.clone();
        cells.set(M::Proyectos, A::Importes, importes);
        Principal::User(Arc::new(perms::Grant {
            login: "carlos".into(),
            cells,
            ..Default::default()
        }))
    };
    let exporta = |importes| {
        USER.sync_scope(quien(importes), || {
            let filas = exportable(&read(&d).unwrap(), &[]);
            claves.each_ref().map(|k| {
                let hoja = &filas.iter().find(|f| f.0.key == *k).unwrap().0;
                (hoja.rate, hoja.budget)
            })
        })
    };
    assert_eq!(exporta(perms::ALL), [(4000, 50_000); 2]);
    assert_eq!(exporta(perms::OWN), [(4000, 50_000), (0, 0)]);
    assert_eq!(exporta(perms::NONE), [(0, 0); 2]);
    USER.sync_scope(quien(perms::OWN), || {
        hacer(&d, &claves[0], costes("41")).unwrap();
        assert_eq!(hacer(&d, &claves[1], costes("41")), Err(DENY));
        hacer(&d, &claves[1], nota("Lo demás, sí")).unwrap();
    });
}
#[test]
fn el_orden_pone_antes_lo_urgente_y_lo_que_vence_primero() {
    let d = db();
    for (titulo, priority, due, phase) in [
        ("hecho", 3, "2030-01-01", 3),
        ("baja", 1, "2030-01-01", 0),
        ("normal sin fecha", 0, "", 0),
        ("normal tarde", 0, "2030-03-01", 0),
        ("normal pronto", 0, "2030-01-05", 0),
        ("urgente", 3, "2030-06-01", 0),
        ("alta", 2, "2030-06-01", 0),
    ] {
        crear(
            &d,
            Edit {
                op: ProjectOp::Create,
                title: titulo.into(),
                due: due.into(),
                priority,
                phase,
                ..Default::default()
            },
        );
    }
    ana(|| {
        let (s, vacio) = (read(&d).unwrap(), Project::default());
        let titulos: Vec<_> = items(&s, &[], &vacio).iter().map(|r| r.title).collect();
        assert_eq!(
            titulos,
            [
                "urgente",
                "alta",
                "normal pronto",
                "normal tarde",
                "normal sin fecha",
                "baja",
                "hecho"
            ]
        );
        // Sin terminar y, de ellos, fuera de plazo: vencer hoy no es retraso.
        assert_eq!(overview(&s, &[], "2030-01-05"), (6, 1));
        assert_eq!(overview(&s, &[], "2030-01-06"), (6, 2));
    });
}
#[test]
fn el_inicio_enlaza_con_una_ruta_que_existe() {
    let d = db();
    let key = crear(&d, proyecto());
    let html = ana(|| brief(&read(&d).unwrap(), &[], "2030-01-05"));
    assert!(
        html.contains(&format!("href='{BASE}?open={key}'")),
        "{html}"
    );
}
#[test]
fn los_avisos_del_panel_no_ensenan_proyectos_ajenos() {
    let d = db();
    let ayer = chrono::Local::now().date_naive() - Days::new(1);
    let key = crear(
        &d,
        Edit {
            title: "Proyecto reservado".into(),
            start: String::new(),
            due: ayer.to_string(),
            ..proyecto()
        },
    );
    let s = read(&d).unwrap();
    let avisos = || work::pending(&s, &[]);
    ana(|| {
        assert_eq!(avisos().len(), 1);
        assert_eq!(avisos()[0].3, format!("{BASE}?open={key}"));
    });
    // Ni a quien solo ve sus proyectos ni a quien no ve ninguno.
    for rol in [perms::SALES, "facturacion"] {
        como("carlos", rol, || assert!(avisos().is_empty(), "{rol}"));
    }
}
