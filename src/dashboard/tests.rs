//! Lo que resume el panel: facturas sin cobrar y últimos movimientos.
use super::panel::recent;
use super::*;

fn factura(ref_: &str, cobro: &str) -> Invoice {
    serde_json::from_value(serde_json::json!({
        "reference": ref_, "date": "2030-01-10", "total": 12100, "payment": cobro
    }))
    .unwrap()
}

#[test]
fn una_factura_abonada_o_cobrada_no_esta_pendiente() {
    let mut s = Settings::default();
    for (k, i) in [
        ("P-1", factura("F-1", "Pendiente")),
        ("P-2", factura("F-2", "Cobrada")),
        ("P-3", factura("F-3", "Sin verificar")),
        ("P-4", factura("F-4", "Pendiente")),
    ] {
        s.invoices.insert(k.into(), i);
    }
    s.invoices.get_mut("P-4").unwrap().credit = serde_json::from_value(
        serde_json::json!({"reference": "R-1", "date": "2030-01-11", "reason": "Error"}),
    )
    .unwrap();
    assert_eq!(unpaid(&s), 2);
    let estados: Vec<_> = s.invoices.values().map(Invoice::state).collect();
    assert_eq!(
        estados,
        [
            Payment::Pending,
            Payment::Paid,
            Payment::Unverified,
            Payment::Credited
        ]
    );
}
#[test]
fn los_ultimos_movimientos_mezclan_fichas_por_fecha() {
    let ficha = |id, history: &[&str]| Contact {
        id,
        history: history.iter().map(|h| h.to_string()).collect(),
        ..Default::default()
    };
    let cs = [
        ficha(
            1,
            &[
                "31/12/2029 23:59 UTC · ana · Alta",
                "02/01/2030 08:00 UTC · ana · Nota · con · puntos",
                "sin fecha",
            ],
        ),
        ficha(2, &["01/01/2030 10:00 UTC · carlos · Alta"]),
    ];
    let filas = |n| -> Vec<_> {
        recent(&cs, n)
            .into_iter()
            .map(|(_, c, quien, que)| (c.id, quien, que))
            .collect()
    };
    // Ordena por fecha, no por el texto: diciembre de 2029 va detrás de enero de 2030.
    assert_eq!(
        filas(9),
        [
            (1, "ana", "Nota · con · puntos"),
            (2, "carlos", "Alta"),
            (1, "ana", "Alta")
        ]
    );
    assert_eq!(filas(2).len(), 2);
}
#[test]
fn la_auditoria_guarda_los_cien_ultimos_apuntes() {
    let mut s = Settings::default();
    for i in 0..120 {
        s.record(format!("Apunte {i}"));
    }
    assert_eq!(s.audit.len(), 100);
    assert!(s.audit[0].ends_with("Apunte 119") && s.audit[99].ends_with("Apunte 20"));
}

#[test]
fn el_registro_calla_el_importe_de_un_cobro_a_quien_no_ve_los_cobros() {
    use perms::{A, M};
    let quien = |ver, importes| {
        let mut cells = perms::Cells::default();
        cells.set(M::Automatizaciones, A::Ver, perms::ALL);
        cells.set(M::Cobros, A::Ver, ver);
        cells.set(M::Cobros, A::Importes, importes);
        team::Principal::User(Arc::new(perms::Grant {
            login: "javi".into(),
            cells,
            ..Default::default()
        }))
    };
    let lee = |p, apunte: &str| team::USER.sync_scope(p, || work::readable(apunte));
    let antes = "2030-01-10 09:00:00 · ana@demo.example";
    for (suceso, tapado) in [
        ("Cobro · F-1 · 12,00 €", "Cobro · F-1 · —"),
        ("Corrección · F-1 · 12,00 €", "Corrección · F-1 · —"),
        // La referencia la escribe una persona: puede llevar el mismo separador.
        ("Cobro · F · 2 · 12,00 €", "Cobro · F · 2 · —"),
    ] {
        let apunte = format!("{antes} · {suceso}");
        for p in [quien(0, 0), quien(perms::ALL, 0), quien(1, 1)] {
            assert_eq!(lee(p, &apunte), format!("{antes} · {tapado}"));
        }
        assert_eq!(lee(quien(perms::ALL, perms::ALL), &apunte), apunte);
        assert_eq!(lee(team::Principal::owner("ana"), &apunte), apunte);
    }
    // El resto de apuntes no cambia.
    for suceso in [
        "Estado de cobro · P-1 · F-1 · Cobrada",
        "Cobros importados · 3",
        "Factura externa · Cobro · P-1",
        "Cobro",
    ] {
        let apunte = format!("{antes} · {suceso}");
        assert_eq!(lee(quien(0, 0), &apunte), apunte);
    }
}

#[test]
fn el_registro_calla_el_importe_del_objetivo_a_quien_no_ve_los_del_centro_de_mando() {
    use perms::{A, M};
    let quien = |importes| {
        let mut cells = perms::Cells::default();
        cells.set(M::Automatizaciones, A::Ver, perms::ALL);
        cells.set(M::Mando, A::Ver, perms::ALL);
        cells.set(M::Mando, A::Importes, importes);
        team::Principal::User(Arc::new(perms::Grant {
            login: "javi".into(),
            cells,
            ..Default::default()
        }))
    };
    let lee = |p, apunte: &str| team::USER.sync_scope(p, || work::readable(apunte));
    let antes = "2026-12-10 09:00:00 · ana@demo.example · Objetivo · 2026-12";
    // Con importe o al quitarlo, el apunte tapado es el mismo.
    for resto in ["6000 · ", "1.234,56 · ", " · "] {
        let apunte = format!("{antes} · {resto}");
        assert_eq!(lee(quien(0), &apunte), format!("{antes} · —"));
        assert_eq!(lee(quien(perms::ALL), &apunte), apunte);
        assert_eq!(lee(team::Principal::owner("ana"), &apunte), apunte);
    }
    // Lo que solo se le parece no cambia.
    for suceso in [
        "Objetivo",
        "Objetivos · 6000",
        "Configuración · x · 6000 · ",
    ] {
        let apunte = format!("2026-12-10 09:00:00 · ana@demo.example · {suceso}");
        assert_eq!(lee(quien(0), &apunte), apunte);
    }
}
