//! Piezas con las que se pintan las fichas: escapado, importes, historial y búsqueda.
use super::{card::timeline, contacts::urlencode, *};
use team::{Principal, USER};

fn como<T>(login: &str, rol: &str, f: impl FnOnce() -> T) -> T {
    USER.sync_scope(Principal::role(login, rol), f)
}

#[test]
fn una_lista_por_paginas_llega_a_todo_y_abre_donde_esta_lo_que_se_pide() {
    let en = |g, p| Sections {
        g,
        p,
        ..Default::default()
    };
    // Sin pasar de una página no hay enlaces, y cada grupo va por su lado.
    assert_eq!(en(0, 1).window(0, 60, "agenda"), (0, 60, String::new()));
    let (desde, cuantas, nav) = en(1, 3).window(1, 125, "agenda");
    assert_eq!((desde, cuantas), (120, 60));
    assert!(nav.contains("p=2") && !nav.contains("Siguiente"), "{nav}");
    assert_eq!(en(1, 3).window(0, 125, "agenda").0, 0);
    // Una página que no existe es la última.
    assert_eq!(en(1, 99).window(1, 125, "agenda").0, 120);
    // Lo que se quiere ver manda sobre la página pedida, y los filtros siguen en los enlaces.
    let (desde, _, nav) = en(0, 1).window_at(0, 125, "proyectos", "&amp;filter=late", Some(60));
    assert_eq!(desde, 60);
    assert!(nav.contains("p=1&amp;filter=late#grupo-0") && nav.contains("p=3&amp;filter=late#"));
}
#[test]
fn el_pie_de_una_lista_larga() {
    assert_eq!(ui::paged(0, 0), (1, 1));
    assert_eq!(ui::paged(7, 101), (2, 2));
    assert_eq!(ui::pager("/crm/informe", "", (1, 1), "3"), "");
    let pie = ui::pager("/crm/informe", "&amp;q=a", (2, 2), "101 presupuestos");
    assert!(pie.contains("href='/crm/informe?p=1&amp;q=a'"), "{pie}");
    assert!(pie.contains("aria-disabled=true>Siguientes"), "{pie}");
}
#[test]
fn el_texto_de_las_personas_no_puede_ser_html() {
    assert_eq!(
        esc("<b a=\"1\" c='2'>&amp;</b>"),
        "&lt;b a=&quot;1&quot; c=&#39;2&#39;&gt;&amp;amp;&lt;/b&gt;"
    );
    assert_eq!(initial("  ángela"), "Á");
    assert_eq!(initial("<x"), "&lt;");
    assert_eq!(initial("   "), "·");
    assert_eq!(urlencode("a b&ñ/?"), "a%20b%26%C3%B1%2F%3F");
}
#[test]
fn los_importes_solo_salen_si_el_perfil_puede_verlos() {
    for (n, texto) in [
        (0, "0,00 €"),
        (5, "0,05 €"),
        (99_999, "999,99 €"),
        (121_050, "1.210,50 €"),
        (7_767_901_218, "77.679.012,18 €"),
        (-5, "−0,05 €"),
        (-145_200, "−1.452,00 €"),
    ] {
        assert_eq!(amount(n), texto);
    }
    como("ana", perms::OWNER, || {
        assert_eq!(money(121_050), "1.210,50 €");
    });
    // Marketing no ve importes: una raya, no un cero.
    como("marta", "marketing", || assert_eq!(money(121_050), "—"));
}
#[test]
fn el_permiso_de_ver_importes_tambien_tiene_alcance() {
    use perms::{A, ALL, Cells, Grant, M, NONE, OWN, SHARED, TEAM};
    use team::{with_money, with_money_of};
    let ficha = |assigned: &str, shared: &[&str]| Contact {
        assigned: assigned.into(),
        shared: shared.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let fichas = [
        ficha("carlos", &[]),
        ficha("laura", &["carlos"]),
        ficha("oscar", &[]),
        ficha("laura", &[]),
        ficha("", &[]),
    ];
    // Lo que ve Carlos, del equipo de Óscar: el importe de cada ficha y, si están todos, la suma.
    let ve = |ver, importes| {
        let mut cells = Cells::default();
        cells.set(M::Presupuestos, A::Ver, ver);
        cells.set(M::Presupuestos, A::Importes, importes);
        let quien = Principal::User(Arc::new(Grant {
            login: "carlos".into(),
            cells,
            team: ["oscar".to_owned()].into(),
            ..Default::default()
        }));
        USER.sync_scope(quien, || {
            with_money(M::Presupuestos, || {
                let cada = fichas
                    .each_ref()
                    .map(|c| with_money_of(M::Presupuestos, c, || money(100)) == "1,00 €");
                // En el centro de mando, que no puede ver, ni los suyos.
                with_money(M::Mando, || {
                    assert_eq!(
                        with_money_of(M::Presupuestos, &fichas[0], || money(100)),
                        "—"
                    )
                });
                // Lo que no dice de qué ficha es sale solo a quien los ve todos.
                assert_eq!(money(100) == "1,00 €", team::sums(M::Presupuestos));
                (cada, team::sums(M::Presupuestos))
            })
        })
    };
    let [si, no] = [true, false];
    assert_eq!(ve(ALL, NONE), ([no; 5], no));
    assert_eq!(ve(ALL, OWN), ([si, no, no, no, no], no));
    assert_eq!(ve(ALL, SHARED), ([si, si, no, no, no], no));
    assert_eq!(ve(ALL, TEAM), ([si, si, si, no, no], no));
    assert_eq!(ve(ALL, ALL), ([si; 5], si));
    // Con el mismo alcance que «Ver», como en los roles de serie, la suma es de lo que ve.
    assert_eq!(ve(OWN, OWN), ([si, no, no, no, no], si));
}
#[test]
fn en_la_vista_previa_no_salen_los_importes_que_no_ve_quien_mira() {
    use perms::{A, ALL, Cells, Grant, M, NONE, OWN, SHARED};
    use team::{with_money, with_money_of};
    let persona = |login: &str, ver, importes| {
        let mut cells = Cells::default();
        cells.set(M::Presupuestos, A::Ver, ver);
        cells.set(M::Presupuestos, A::Importes, importes);
        Grant {
            login: login.into(),
            cells,
            ..Default::default()
        }
    };
    let ficha = Contact {
        assigned: "laura".into(),
        ..Default::default()
    };
    // Carlos mira como Laura, que ve lo suyo y sus importes: el de su ficha y las dos sumas.
    let ve = |ver, importes| {
        let quien = Principal::User(Arc::new(Grant {
            observer: Some(Box::new(persona("carlos", ver, importes))),
            ..persona("laura", OWN, OWN)
        }));
        USER.sync_scope(quien, || {
            with_money(M::Presupuestos, || {
                [
                    with_money_of(M::Presupuestos, &ficha, || money(100)) == "1,00 €",
                    money(100) == "1,00 €",
                    team::sums(M::Presupuestos),
                ]
            })
        })
    };
    assert_eq!(ve(ALL, ALL), [true; 3]);
    for menos in [SHARED, OWN, NONE] {
        assert_eq!(ve(ALL, menos), [false; 3]);
    }
}
#[test]
fn el_historial_va_de_lo_ultimo_a_lo_primero() {
    assert!(timeline(&[]).contains("Sin actividad"));
    let html = timeline(&[
        "01/02/2019 09:30 UTC · ana · Alta · <web>".into(),
        "apunte antiguo sin fecha".into(),
    ]);
    // La hora es la de la empresa, no la que está guardada.
    let hora = ui::moment("2019-02-01T09:30:00+00:00");
    assert_eq!(
        html,
        format!(
            "<ol class=tl><li><span>apunte antiguo sin fecha</span></li>\
             <li><span>Alta · &lt;web&gt;</span><small>{hora} · ana</small></li></ol>"
        )
    );
    // Las tres formas de apuntar una marca, y la huella de un contrato, que va aparte.
    let huella = "ab".repeat(32);
    let html = timeline(&[
        format!(
            "2019-02-01T09:30:12.123456789+00:00 · ana · P-1 · Invitación de firma generada · {huella}"
        ),
        "2019-02-01 09:30:12.5 UTC · luis · Enviado".into(),
        format!(
            "P-1 · Aceptación remota por código · Eva · 2019-02-01T09:30:12+00:00 · Huella SHA-256 {huella}"
        ),
    ]);
    assert!(html.contains(&format!("<span>Enviado</span><small>{hora} · luis</small>")));
    assert!(html.contains(&format!(
        "P-1 · Aceptación remota por código · Eva · {hora}</span><details"
    )));
    assert!(html.contains(&format!(
        "<span>P-1 · Invitación de firma generada</span><small>{hora} · ana</small><details"
    )));
    assert_eq!(html.matches(&huella).count(), 2);
    assert!(!html.contains("UTC") && !html.contains("2019-02"));
}
#[test]
fn de_un_correo_importado_se_lee_la_frase_y_el_texto_va_plegado() {
    // Se dice en la hora del servidor, que al probar puede ser cualquiera.
    let a = ui::moment("2019-02-01T09:30:00+00:00");
    let importado = "Correo recibido · De Eva <eva@y.example> · Presupuesto\nHola:\n<b>";
    let html = timeline(&[format!("2019-02-01T09:30:12.5+00:00 · ana · {importado}")]);
    assert_eq!(
        html,
        format!(
            "<ol class=tl><li><span>Correo recibido · De Eva &lt;eva@y.example&gt; · Presupuesto</span><small>{a} · ana</small><details><summary>Ver el texto</summary><p class=tltext>Hola:\n&lt;b&gt;</p></details></li></ol>"
        )
    );
    // Lo que apunta una persona, o nadie, no se hace pasar por un correo.
    for otro in [
        format!("2019-02-01T09:30:00+00:00 · ana · Nota · {importado}"),
        importado.into(),
    ] {
        assert!(!timeline(&[otro]).contains("Ver el texto"));
    }
}
#[test]
fn una_ficha_que_no_se_alcanza_contesta_como_si_no_existiera() {
    use perms::{A, M, SALES};
    let db = Database::builder()
        .create_with_backend(redb::backends::InMemoryBackend::new())
        .unwrap();
    let busca = |id| find(&db, id).map(|c| c.id);
    // Sin la tabla no se puede leer: es un fallo, no una ficha que falta.
    como("carlos", SALES, || {
        assert_eq!(busca(1), Err(StatusCode::INTERNAL_SERVER_ERROR))
    });
    let ficha = Contact {
        id: 1,
        stage: Stage::Client,
        assigned: "carlos".into(),
        ..Default::default()
    };
    let tx = db.begin_write().unwrap();
    tx.open_table(TABLE)
        .unwrap()
        .insert(1, serde_json::to_string(&ficha).unwrap().as_str())
        .unwrap();
    tx.commit().unwrap();
    como("carlos", SALES, || {
        assert_eq!(busca(1), Ok(1));
        assert_eq!(busca(2), Err(StatusCode::NOT_FOUND));
        let con = |m, a| find_on(&db, 1, m, a).map(|c| c.id);
        assert_eq!(con(M::Presupuestos, A::Descargar), Ok(1));
        assert_eq!(con(M::Facturacion, A::Ver), Err(StatusCode::NOT_FOUND));
    });
    como("laura", SALES, || {
        assert_eq!(busca(1), Err(StatusCode::NOT_FOUND))
    });
}
