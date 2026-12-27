use super::*;
use serde_json::{Value, json};

fn quote(number: &str, email: &str) -> Value {
    json!({"number": number, "date": "2030-01-05", "item": "Reforma", "qty": 1, "unit": 10000,
        "rate": 21, "tax": 2100, "total": 12100, "status": "Aceptado", "terms": "Lo hablado en su casa",
        "client": ["Marta Ruiz", email]})
}
/// Marta, con dos presupuestos aceptados, y Luis, que no tiene nada que ver.
fn world(settings: Value) -> Database {
    let db = Database::builder()
        .create_with_backend(redb::backends::InMemoryBackend::new())
        .unwrap();
    let tx = db.begin_write().unwrap();
    {
        let mut t = tx.open_table(crate::contacts::store::TABLE).unwrap();
        for (id, name, email) in [
            (1, "Marta Ruiz", "marta@casa.example"),
            (2, "Luis Sanz", "luis@casa.example"),
        ] {
            let text = json!({"id": id, "name": name, "company": "", "email": email, "phone": "600000001",
                "assigned": "ana", "stage": "Cliente", "history": ["Nota privada"],
                "profile": {"tax": "00000000T", "address": "Calle Mayor 1", "notes": "Paga tarde"},
                "tasks": [{"uid": "seg-1", "date": "2030-02-01", "text": "Llamar", "done": false}],
                "quotes": [quote(&format!("P-000{id}-1"), email), quote(&format!("P-000{id}-2"), email)]});
            t.insert(id, text.to_string().as_str()).unwrap();
        }
        tx.open_table(directory::CHANGES).unwrap();
        tx.open_table(dashboard::facturas::archive::FILES).unwrap();
        tx.open_table(dashboard::SETTINGS)
            .unwrap()
            .insert(0, settings.to_string().as_str())
            .unwrap();
        tx.open_table(import::records::PAST)
            .unwrap()
            .insert(
                1,
                json!({"id": 1, "number": "7", "client": 1, "name": "Marta Ruiz", "tax": "00000000T"})
                    .to_string()
                    .as_str(),
            )
            .unwrap();
        let line = |label: &str| json!({"row": 1, "status": "Creado", "label": label, "notes": ["marta@casa.example"]});
        let journal = json!({
            "made": [{"t": "c", "id": "1", "label": "Marta Ruiz"}, {"t": "c", "id": "2", "label": "Luis Sanz"}],
            "changed": [{"t": "c", "id": "1", "label": "Marta", "fields": [["phone", "600000001", "600000002"]]}],
            "rows": [line("Marta Ruiz")]});
        tx.open_table(import::records::JOURNALS)
            .unwrap()
            .insert(1, journal.to_string().as_str())
            .unwrap();
    }
    tx.commit().unwrap();
    db
}
fn invoice(fiscal: Value) -> Value {
    json!({"reference": "F-1", "date": "2030-01-10", "total": 12100, "payment": "Pendiente", "fiscal": fiscal})
}
fn settings(invoices: Value) -> Value {
    json!({"goals": {}, "invoices": invoices, "drafts": {}, "projects": {
        "P-0001-1": {"title": "Cocina de Marta"}, "K-1": {"title": "Baño de Marta", "client": 1},
        "P-0002-1": {"title": "De Luis"}, "K-2": {"title": "De Luis", "client": 2}}})
}
fn owner<T>(f: impl FnOnce() -> T) -> T {
    team::USER.sync_scope(team::Principal::owner("ana"), f)
}
fn card(db: &Database, id: u64) -> Option<Contact> {
    crate::contacts::store::find(db, id).unwrap()
}
/// Borra a Marta y deja comprobado lo que vale siempre.
fn gone(db: &Database) {
    let c = card(db, 1).unwrap();
    owner(|| store::take(db, &c, 3)).unwrap();
    let s = dashboard::read(db).unwrap();
    assert_eq!(
        s.projects().keys().collect::<Vec<_>>(),
        ["K-2", "P-0002-1"],
        "los proyectos de Luis se quedan"
    );
    assert!(card(db, 2).is_some_and(|c| c.quotes.len() == 2 && !c.erased));
    let journal: Vec<import::records::Journal> =
        import::records::list(db, import::records::JOURNALS).unwrap();
    let text = import::records::json(&journal[0]).unwrap();
    assert!(text.contains("Luis Sanz") && text.contains("Contacto borrado"));
    assert!(!text.contains("Marta") && !text.contains("60000000") && !text.contains("marta@"));
    let audit = org::dump(db).unwrap();
    assert!(
        audit
            .iter()
            .any(|(_, e)| e.contains("Ficha 1") && !e.contains("Marta"))
    );
}
#[test]
fn sin_facturas_no_queda_nada() {
    let db = world(settings(json!({})));
    gone(&db);
    assert!(card(&db, 1).is_none());
    // La factura que se importó lleva dentro el nombre y el NIF: sigue, sin ficha.
    let past: Vec<import::records::Past> =
        import::records::list(&db, import::records::PAST).unwrap();
    assert_eq!((past[0].client, past[0].name.as_str()), (0, "Marta Ruiz"));
}
#[test]
fn con_facturas_quedan_ellas_y_a_nombre_de_quien() {
    let fiscal = json!({"issuer": "", "name": "Marta Ruiz García", "tax": "00000000T", "address": "Calle Mayor 1",
        "operation": "2030-01-10", "withheld": 0, "lines": []});
    for (fiscal, name, tax) in [
        (fiscal, "Marta Ruiz García", ""),
        // Si no se prepararon sus datos fiscales, solo están en la ficha.
        (Value::Null, "Marta Ruiz", "00000000T"),
    ] {
        let db = world(settings(json!({"P-0001-2": invoice(fiscal)})));
        gone(&db);
        let left = card(&db, 1).unwrap();
        assert!(left.erased && left.name == name && left.profile.tax == tax);
        assert_eq!(
            left.assigned, "ana",
            "quien la llevaba sigue viendo su cobro"
        );
        assert_eq!(left.quotes.len(), 1);
        assert_eq!(left.quotes[0].number, "P-0001-2");
        let text = serde_json::to_string(&left).unwrap();
        for word in [
            "marta@",
            "6000",
            "Nota",
            "Paga tarde",
            "Llamar",
            "Lo hablado",
        ] {
            assert!(!text.contains(word), "{word}");
        }
        // Ni la persona propietaria la ve, pero su factura sí.
        owner(|| {
            use perms::{A, M};
            assert!(!team::sees(&left) && !team::on(M::Presupuestos, A::Ver, &left));
            assert!(team::bills(M::Facturacion, A::Ver, &left));
            assert!(matches!(find(&db, 1), Err(Refusal::Missing)));
            assert_eq!(work::billable(&db, M::Cobros, A::Ver).unwrap().len(), 2);
            assert_eq!(directory::visible(&db).unwrap().len(), 1);
        });
    }
}
#[test]
fn el_numero_de_la_ultima_ficha_no_se_repite() {
    let db = world(settings(json!({})));
    let c = card(&db, 2).unwrap();
    owner(|| store::take(&db, &c, 0)).unwrap();
    let blank = card(&db, 2).unwrap();
    assert!(blank.erased && blank.name.is_empty() && blank.quotes.is_empty());
}
