use super::*;
use guard::Config;
use team::{Principal, USER};
fn db() -> Database {
    let d = Database::builder()
        .create_with_backend(redb::backends::InMemoryBackend::new())
        .unwrap();
    let tx = d.begin_write().unwrap();
    tx.open_table(TABLE).unwrap();
    tx.open_table(sales::PRODUCTS).unwrap();
    tx.commit().unwrap();
    d
}
fn owner<T>(f: impl FnOnce() -> T) -> T {
    USER.sync_scope(Principal::owner("ana"), f)
}
fn op(name: &str) -> Action {
    Action {
        op: Op::parse(name),
        id: 1,
        ..Default::default()
    }
}
fn alta() -> Action {
    Action {
        name: "Ejemplo".into(),
        email: "Cliente@example.org".into(),
        ..op("alta")
    }
}
fn draft() -> Action {
    Action {
        price: "10,05".into(),
        qty: 2,
        rate: 21,
        text: "Servicio".into(),
        ..op("presupuesto")
    }
}
fn status(s: &str) -> Action {
    Action {
        status: s.into(),
        ..op("estado")
    }
}
fn quoted() -> Database {
    let d = db();
    change(&d, alta()).unwrap();
    change(&d, draft()).unwrap();
    d
}
#[test]
fn ciclo_desde_lead_hasta_aceptacion() {
    owner(|| {
        let d = quoted();
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.stage, Stage::Lead);
        assert_eq!(c.quotes[0].total, 2432);
        assert!(change(&d, status("Aceptado")).is_err());
        change(&d, status("Enviado")).unwrap();
        assert!(change(&d, status("Enviado")).is_err());
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.tasks.len(), 1);
        assert!(!c.tasks[0].done);
        assert!(
            change(
                &d,
                Action {
                    op: Op::Line,
                    ..draft()
                }
            )
            .is_err()
        );
        change(&d, status("Aceptado")).unwrap();
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.quotes[0].status, QuoteStatus::Accepted);
        assert!(c.tasks[0].done);
        assert!(change(&d, status("Rechazado")).is_err());
    })
}
/// Su correo se ha parado antes de salir: vuelve a ser el borrador que era.
#[test]
fn un_presupuesto_cuyo_correo_se_para_vuelve_a_borrador() {
    let d = owner(quoted);
    let recall = |n: &str| cards::recall(&d, 1, 0, n);
    let read = || owner(|| contacts::find(&d, 1).unwrap());
    let json = |c: &Contact| serde_json::to_string(&c.quotes).unwrap();
    owner(|| {
        let before = json(&read());
        assert!(recall("P-0001-001").is_err(), "no se ha enviado");
        change(&d, status("Enviado")).unwrap();
        assert!(recall("P-0001-002").is_err(), "es otro");
        recall("P-0001-001").unwrap();
        let c = read();
        assert_eq!(json(&c), before);
        assert!(c.tasks[0].cancelled && !c.tasks[0].done && c.tasks[0].revision == 1);
        assert!(
            c.history
                .last()
                .unwrap()
                .contains("P-0001-001 · Vuelve a borrador")
        );
        // Se puede enviar otra vez, con un seguimiento nuevo.
        change(&d, status("Enviado")).unwrap();
        assert_eq!(read().tasks.iter().filter(|t| t.pending()).count(), 1);
    });
    // Quien no puede enviarlo tampoco lo devuelve.
    USER.sync_scope(Principal::sales("b"), || {
        assert!(recall("P-0001-001").is_err())
    });
    owner(|| {
        change(&d, status("Aceptado")).unwrap();
        assert!(recall("P-0001-001").is_err(), "ya está aceptado");
        assert_eq!(read().quotes[0].status, QuoteStatus::Accepted);
        assert!(read().tasks[1].done)
    })
}
#[test]
fn rechazo_cierra_solo_su_seguimiento() {
    owner(|| {
        let d = quoted();
        change(&d, draft()).unwrap();
        for index in 0..2 {
            change(
                &d,
                Action {
                    index,
                    ..status("Enviado")
                },
            )
            .unwrap();
        }
        change(&d, status("Rechazado")).unwrap();
        let c = contacts::find(&d, 1).unwrap();
        assert!(c.tasks[0].done);
        assert!(!c.tasks[1].done);
        assert_eq!(c.quotes[1].status, QuoteStatus::Sent);
    })
}
#[test]
fn importes_invalidos_no_escriben() {
    owner(|| {
        let d = quoted();
        for price in ["1.00,25", "-10", "1,002", "", "NaN", "10000000"] {
            assert!(
                change(
                    &d,
                    Action {
                        price: price.into(),
                        ..draft()
                    }
                )
                .is_err()
            )
        }
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.quotes.len(), 1);
        assert_eq!(c.history.len(), 2);
    })
}
#[test]
fn un_importe_se_escribe_con_miles_o_sin_ellos() {
    for (texto, n) in [
        ("1452", 145_200),
        ("1452,5", 145_250),
        ("1452,00 €", 145_200),
        ("1.452,00", 145_200),
        ("1.452,00 €", 145_200),
        ("1.452,00€", 145_200),
        ("1.452", 145_200),
        (" 9.999.999,99 ", 999_999_999),
        // Un punto que no separa miles sigue siendo la coma decimal.
        ("1.5", 150),
        ("10.50", 1_050),
        ("1452.50", 145_250),
        ("0,05", 5),
    ] {
        assert_eq!(cents(texto), Ok(n), "{texto}");
    }
    for mal in [
        "",
        "€",
        ",5",
        "abc",
        "-5",
        "1,452",
        "1,452.00",
        "1.452.00",
        "14.52,00",
        "1.45.200,00",
        "0.125",
        "1.4520",
        "1452,005",
        "1 452",
        "10.000.000",
    ] {
        assert!(cents(mal).is_err(), "{mal}");
    }
}
#[test]
fn redondeo_y_estabilidad_de_enlaces() {
    owner(|| {
        let d = quoted();
        let original = serde_json::to_string(&contacts::find(&d, 1).unwrap().quotes[0]).unwrap();
        change(
            &d,
            Action {
                price: "0,05".into(),
                qty: 1,
                rate: 10,
                ..draft()
            },
        )
        .unwrap();
        change(
            &d,
            Action {
                index: 1,
                op: Op::Line,
                ..draft()
            },
        )
        .unwrap();
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.quotes[1].tax, 423);
        assert_eq!(c.quotes[1].total, 2438);
        change(
            &d,
            Action {
                index: 1,
                row: 1,
                ..op("quitar")
            },
        )
        .unwrap();
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.quotes[1].total, 6);
        assert_eq!(serde_json::to_string(&c.quotes[0]).unwrap(), original);
    })
}
#[test]
fn version_anterior_no_firma_un_contrato_nuevo() {
    owner(|| {
        let d = quoted();
        change(&d, status("Enviado")).unwrap();
        change(&d, status("Aceptado")).unwrap();
        let version = |text: &str| {
            change(
                &d,
                Action {
                    text: text.into(),
                    ..op("contrato")
                },
            )
            .unwrap();
            serde_json::to_value(contacts::find(&d,1).unwrap()).unwrap()["quotes"][0]["contract"]["hash"].as_str().unwrap().to_string()
        };
        let first = version("V1");
        let second = version("V2");
        let sign = |status: String| {
            change(
                &d,
                Action {
                    name: "María Pérez".into(),
                    stage: "acepto".into(),
                    status,
                    ..op("firmar")
                },
            )
        };
        assert!(sign(first).is_err());
        assert!(sign(second.clone()).is_ok());
        assert!(sign(second).is_err());
        assert!(
            change(
                &d,
                Action {
                    text: "V3".into(),
                    ..op("contrato")
                }
            )
            .is_err()
        )
    })
}
#[test]
fn se_puede_dar_de_alta_a_quien_ya_es_cliente() {
    let d = owner(quoted);
    let new = |stage: &str, email: &str| Action {
        stage: stage.into(),
        email: email.into(),
        ..alta()
    };
    USER.sync_scope(Principal::owner("ana"), || {
        let stage = |id| contacts::find(&d, id).unwrap().stage;
        assert_eq!(
            stage(change(&d, new("", "uno@x.example")).unwrap()),
            Stage::Lead
        );
        assert_eq!(
            stage(change(&d, new("Cliente", "dos@x.example")).unwrap()),
            Stage::Client
        );
        // Solo esas dos: ni otra fase, ni una ficha que nazca archivada.
        for other in ["Oportunidad", "Archivado", "otra"] {
            assert!(change(&d, new(other, "tres@x.example")).is_err());
        }
    });
    // Sin permiso para llevar clientes, la ficha se crea, pero no como cliente.
    USER.sync_scope(Principal::agent(), || {
        assert_eq!(
            cards::may_start_as_client(),
            change(&d, new("Cliente", "tres@x.example")).is_ok()
        )
    })
}
#[test]
fn no_hay_propietario_implicito() {
    let d = owner(quoted);
    assert!(!team::owner());
    assert!(all(&d).unwrap().is_empty());
    assert!(change(&d, alta()).is_err());
    assert_eq!(stored_contacts(&d).unwrap().len(), 1);
    for p in [Principal::sales(""), Principal::owner("")] {
        USER.sync_scope(p, || {
            assert!(!team::owner());
            assert!(!team::sees(&Contact::default()));
            assert!(!team::may_change(Op::Create))
        })
    }
}
#[test]
fn mcp_operaciones_limitadas() {
    let d = owner(quoted);
    USER.sync_scope(Principal::agent(), || {
        assert!(!team::owner());
        assert_eq!(all(&d).unwrap().len(), 1);
        for action in [
            "asignar", "estado", "producto", "activar", "firmar", "editar", "quitar", "correo",
            "futuro",
        ] {
            assert!(!team::may_change(Op::parse(action)));
        }
        assert!(change(&d, status("Enviado")).is_err());
        change(
            &d,
            Action {
                text: "Revisar".into(),
                ..op("nota")
            },
        )
        .unwrap();
        assert!(
            contacts::find(&d, 1)
                .unwrap()
                .history
                .last()
                .unwrap()
                .contains("MCP")
        );
    })
}
#[test]
fn comerciales_aislados() {
    let d = db();
    USER.sync_scope(Principal::sales("a"), || {
        change(&d, alta()).unwrap();
        assert_eq!(contacts::find(&d, 1).unwrap().assigned, "a")
    });
    USER.sync_scope(Principal::sales("b"), || {
        assert!(all(&d).unwrap().is_empty());
        assert!(contacts::find(&d, 1).is_err());
        assert!(change(&d, draft()).is_err())
    });
    owner(|| assert!(contacts::find(&d, 1).is_ok()));
}
#[test]
fn configuracion_y_cabeceras() {
    for origin in ["", "http://test", "https://test/extra", "https://a@b"] {
        for access in ["", "tailscale", "internet"] {
            assert!(Config::new(access, origin.into()).is_err())
        }
    }
    assert!(Config::new("abierto", "https://test".into()).is_err());
    let cfg = Config::new("", "https://test".into()).unwrap();
    let mut h = HeaderMap::new();
    assert!(cfg.identify(&h, false).is_none());
    h.insert("tailscale-user-login", HeaderValue::from_static("ana"));
    assert!(cfg.identify(&h, true).is_none());
    h.insert("origin", HeaderValue::from_static("https://test"));
    assert_eq!(cfg.identify(&h, true).as_deref(), Some("ana"));
    // Por internet esa cabecera la puede poner cualquiera: no identifica a nadie. En local, tampoco.
    for net in [org::Net::Public, org::Net::Local(8080)] {
        let open = Config { net, ..cfg.clone() };
        assert!(open.ours(&h) && open.identify(&h, true).is_none());
    }
    h.append("tailscale-user-login", HeaderValue::from_static("rep"));
    assert!(cfg.identify(&h, true).is_none());
    h.append("origin", HeaderValue::from_static("https://test"));
    assert!(!cfg.ours(&h))
}
/// El modo de prueba relaja la entrada: solo existe para el propio ordenador.
#[test]
fn el_modo_local_solo_vale_en_el_propio_ordenador() {
    for (origin, port) in [
        ("http://localhost:8080", 8080),
        ("http://127.0.0.1:12530", 12530),
        ("http://[::1]:8080", 8080),
        ("http://localhost", 80),
    ] {
        let cfg = Config::new("local", origin.into()).unwrap();
        assert_eq!(cfg.net, org::Net::Local(port), "{origin}");
    }
    for origin in [
        "",
        "https://localhost:8080",
        "http://localhost.example:8080",
        "http://localhost@crm.example",
        "http://localhost:8080@crm.example",
        "http://localhost:80",
        "http://localhost:08080",
        "http://localhost:0",
        "http://localhost:99999",
        "http://localhost:",
        "http://localhost:8080/",
        "http://localhost:8080/crm",
        "http://127.0.0.1.example",
        "http://127.0.0.2:8080",
        "http://0.0.0.0:8080",
        "http://192.168.1.10:8080",
        "http://crm.example",
        "https://crm.example",
        "HTTP://localhost:8080",
        " http://localhost:8080",
    ] {
        assert!(Config::new("local", origin.into()).is_err(), "{origin}");
    }
}

#[test]
fn agenda_ciclo_y_avisos() {
    owner(|| {
        let d = db();
        change(&d, alta()).unwrap();
        let meeting = || Action {
            text: "Visita".into(),
            tipo: "Reunión".into(),
            date: "2027-01-21".into(),
            hora: "11:00".into(),
            duracion: "45".into(),
            aviso: "15".into(),
            lugar: "Sala A".into(),
            ..op("tarea")
        };
        for a in [
            Action {
                hora: String::new(),
                ..meeting()
            },
            Action {
                aviso: "-1".into(),
                ..meeting()
            },
            Action {
                duracion: "0".into(),
                ..meeting()
            },
            Action {
                hora: "25:00".into(),
                ..meeting()
            },
        ] {
            assert!(change(&d, a).is_err())
        }
        change(&d, meeting()).unwrap();
        let c = contacts::find(&d, 1).unwrap();
        let t = &c.tasks[0];
        let uid = t.uid.clone();
        let when = t.reminder().unwrap();
        assert_eq!(when.format("%H:%M").to_string(), "10:45");
        let due = |at: chrono::DateTime<chrono::Local>| t.bell().unwrap().due(at);
        assert_eq!(due(when - chrono::Duration::minutes(1)), None);
        let key = due(when).unwrap();
        // El mismo aviso hasta que acaba el día y, si no se hace, otro a la mañana siguiente.
        let at = |days: i64, hour: u32| {
            let day = when.date_naive() + chrono::Duration::days(days);
            let time = day.and_hms_opt(hour, 30, 0).unwrap();
            time.and_local_timezone(chrono::Local).unwrap()
        };
        assert_eq!(due(at(0, 23)).as_ref(), Some(&key));
        assert_eq!(due(at(1, 8)), None);
        let late = due(at(1, 9)).unwrap();
        assert_ne!(late, key);
        assert_eq!(due(at(7, 23)), Some(late));
        assert_eq!(due(at(8, 9)), None);
        let reschedule = || Action {
            op: Op::Reschedule,
            reference: uid.clone(),
            aviso: "anterior".into(),
            ..meeting()
        };
        assert!(
            change(
                &d,
                Action {
                    reference: "otro".into(),
                    ..reschedule()
                }
            )
            .is_err()
        );
        change(&d, reschedule()).unwrap();
        let t = &contacts::find(&d, 1).unwrap().tasks[0];
        assert_eq!(t.uid, uid);
        assert_eq!(
            t.reminder().unwrap().format("%F %H:%M").to_string(),
            "2027-01-20 09:00"
        );
        let cancel = || Action {
            op: Op::Cancel,
            reference: uid.clone(),
            ..meeting()
        };
        assert!(change(&d, cancel()).is_err());
        change(
            &d,
            Action {
                status: "confirmar".into(),
                ..cancel()
            },
        )
        .unwrap();
        assert!(change(&d, reschedule()).is_err());
        assert!(change(&d, op("hecho")).is_err());
        let c = contacts::find(&d, 1).unwrap();
        assert!(c.tasks[0].cancelled && !c.tasks[0].done && c.tasks[0].reminder().is_none());
        assert!(activities::open_tasks(&[c]).is_empty());
    })
}
#[test]
fn vigencia_limita_revision() {
    owner(|| {
        let d = quoted();
        let end = (chrono::Local::now().date_naive() + chrono::Days::new(2)).to_string();
        assert!(
            change(
                &d,
                Action {
                    expires: Some("2001-02-01".into()),
                    ..op("condiciones")
                }
            )
            .is_err()
        );
        change(
            &d,
            Action {
                expires: Some(end.clone()),
                review_days: Some(10),
                ..op("condiciones")
            },
        )
        .unwrap();
        change(&d, status("Enviado")).unwrap();
        let c = contacts::find(&d, 1).unwrap();
        assert_eq!(c.tasks[0].date, end);
        assert_eq!(c.quotes[0].review_days, 10);
        assert!(change(&d, op("condiciones")).is_err());
    })
}
#[test]
fn avisos_del_movil_solo_de_lo_que_ve_cada_persona() {
    let d = db();
    USER.sync_scope(Principal::sales("a"), || change(&d, alta()).unwrap());
    USER.sync_scope(Principal::sales("b"), || {
        change(
            &d,
            Action {
                name: "Otro".into(),
                email: "otro@example.org".into(),
                ..op("alta")
            },
        )
        .unwrap()
    });
    let grant = |p: Principal| match p {
        Principal::User(g) => g,
        Principal::Agent(_) => unreachable!(),
    };
    // Cada comercial recibe avisos de su ficha y de ninguna otra; la dirección, de las dos.
    let a = iphone::events(&d, &grant(Principal::sales("a")), false).unwrap();
    let b = iphone::events(&d, &grant(Principal::sales("b")), false).unwrap();
    let all = iphone::events(&d, &grant(Principal::owner("ana")), false).unwrap();
    assert_eq!(a[0].len(), 1);
    assert_eq!(b[0].len(), 1);
    assert!(a[0].is_disjoint(&b[0]));
    assert_eq!(all[0].len(), 2);
    // Un perfil sin acceso a clientes no recibe nada.
    let none = iphone::events(&d, &grant(Principal::role("c", "trabajador")), false).unwrap();
    assert!(none.iter().all(|s| s.is_empty()));
    // Quien ve toda la empresa puede pedir solo lo suyo: lo que lleva o comparten con ella.
    let mine = |who: &str| iphone::events(&d, &grant(Principal::owner(who)), true).unwrap();
    assert_eq!(mine("a")[0], a[0]);
    assert!(mine("ana").iter().all(|s| s.is_empty()));
    // Un seguimiento para hoy avisa a quien lleva la ficha y a quien ve toda la empresa.
    let id = a[0].first().unwrap().split_once('-').unwrap().0;
    let today = chrono::Local::now().date_naive().to_string();
    USER.sync_scope(Principal::sales("a"), || {
        let task = Action {
            id: id.parse().unwrap(),
            text: "Llamar".into(),
            date: today.clone(),
            ..op("tarea")
        };
        change(&d, task).unwrap()
    });
    // A partir de las nueve; antes, a nadie.
    let due = usize::from(chrono::Local::now().format("%H").to_string().as_str() >= "09");
    let tasks = |p: Principal, mine| iphone::events(&d, &grant(p), mine).unwrap()[2].len();
    assert_eq!(tasks(Principal::sales("a"), false), due);
    assert_eq!(tasks(Principal::sales("b"), false), 0);
    assert_eq!(tasks(Principal::owner("ana"), false), due);
    assert_eq!(tasks(Principal::owner("ana"), true), 0);
}
#[test]
fn reasignar_oportunidades_sigue_al_responsable_efectivo() {
    let d = db();
    let id = USER.sync_scope(Principal::sales("a"), || change(&d, alta()).unwrap());
    // Una oportunidad creada en el CRM (sin responsable propio) y otra importada a nombre de «a».
    let put = |f: &dyn Fn(&mut Contact)| {
        let mut c = stored_contacts(&d)
            .unwrap()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap();
        f(&mut c);
        let tx = d.begin_write().unwrap();
        tx.open_table(TABLE)
            .unwrap()
            .insert(c.id, serde_json::to_string(&c).unwrap().as_str())
            .unwrap();
        tx.commit().unwrap();
    };
    put(&|c| {
        c.deals = vec![
            Deal {
                id: 1,
                name: "Propia de la ficha".into(),
                status: DealStatus::Open,
                ..Default::default()
            },
            Deal {
                id: 2,
                name: "Importada".into(),
                status: DealStatus::Open,
                owner: "a".into(),
                ..Default::default()
            },
        ]
    });
    let load = |who: &str| people::workload(&d).get(who).copied().unwrap_or_default();
    let owners = || -> (String, Vec<String>) {
        let c = stored_contacts(&d).unwrap().remove(0);
        (c.assigned, c.deals.into_iter().map(|x| x.owner).collect())
    };
    assert_eq!(load("a")[2], 2, "cuenta también la que hereda de la ficha");
    // Solo oportunidades: la ficha sigue con «a» y las dos quedan a nombre de «b».
    let only = [org::Records::Deals];
    assert_eq!(owner(|| people::reassign(&d, "a", "b", &only)).unwrap(), 2);
    assert_eq!(
        owners(),
        ("a".to_owned(), vec!["b".to_owned(), "b".to_owned()])
    );
    assert_eq!((load("a")[2], load("b")[2]), (0, 2));
    // Repetirlo no mueve nada: ya no hay oportunidades de «a».
    assert_eq!(owner(|| people::reassign(&d, "a", "b", &only)).unwrap(), 0);
    // Ficha y oportunidades a la vez: las que no tienen responsable propio acompañan a la ficha.
    put(&|c| {
        c.deals[0].owner.clear();
        c.deals[1].owner = "a".into()
    });
    let both = [
        org::Records::Clients,
        org::Records::Leads,
        org::Records::Deals,
    ];
    assert_eq!(owner(|| people::reassign(&d, "a", "c", &both)).unwrap(), 3);
    assert_eq!(
        owners(),
        ("c".to_owned(), vec![String::new(), String::new()])
    );
    assert_eq!((load("a")[2], load("c")[2]), (0, 2));
    // Sin destino y sin mover la ficha, la oportunidad heredada no tiene a quién pasar.
    assert_eq!(owner(|| people::reassign(&d, "c", "", &only)).unwrap(), 0);
}
