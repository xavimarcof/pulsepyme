//! Lo que no puede fallar: que un teléfono sea el que es, que no se escriba dos veces, que un aviso repetido no
//! cambie nada y que lo guardado se borre y se copie entero.
use super::*;

fn base() -> Database {
    let db = redb::Builder::new()
        .create_with_backend(redb::backends::InMemoryBackend::new())
        .expect("base");
    store::change(&db, |_| Ok::<_, String>(())).expect("tablas");
    db
}
#[test]
fn los_telefonos_llevan_su_prefijo() {
    for (text, wa) in [
        ("600 111 222", "34600111222"),
        ("93 311 22 33", "34933112233"),
        ("+34 600-111-222", "34600111222"),
        ("0034 600111222", "34600111222"),
        ("34600111222", "34600111222"),
        ("(+32) 475 12 34 56", "32475123456"),
        ("600111222 / 933112233", "34600111222"),
    ] {
        assert_eq!(dial(text).as_deref(), Some(wa), "{text}");
    }
    // Sin prefijo no se adivina: se escribiría a otra persona.
    for text in [
        "",
        "475 12 34 56 7",
        "12345",
        "extensión 4",
        "020 7946 0958",
    ] {
        assert_eq!(dial(text), None, "{text}");
    }
    assert_eq!(spell("34600111222"), "+34 600 111 222");
    assert_eq!(spell("32475123456"), "+32475123456");
}
#[test]
fn un_estado_no_va_hacia_atras() {
    let mut m = Message {
        state: Trip::Sent,
        ..Default::default()
    };
    m.advance(Trip::Read, "");
    m.advance(Trip::Delivered, "");
    m.advance(Trip::Failed, "tarde");
    assert_eq!((m.state, m.why.as_str()), (Trip::Read, ""));
    m.state = Trip::Sent;
    m.advance(Trip::Failed, "no tiene WhatsApp");
    m.advance(Trip::Delivered, "");
    assert_eq!(
        (m.state, m.why.as_str()),
        (Trip::Failed, "no tiene WhatsApp")
    );
}
#[test]
fn un_envio_a_medias_no_parece_que_sigue_saliendo() {
    let m = Message {
        at: 1000,
        state: Trip::Sending,
        ..Default::default()
    };
    assert_eq!(m.now(1000 + STUCK), Trip::Sending);
    assert_eq!(m.now(1001 + STUCK), Trip::Unsure);
}
#[test]
fn la_ventana_dura_un_dia() {
    let t = Thread {
        heard: 5000,
        ..Default::default()
    };
    assert!(t.open(5000 + WINDOW - 1) && !t.open(5000 + WINDOW));
    assert!(!Thread::default().open(org::now()));
}
#[test]
fn se_borra_todo_lo_de_una_ficha_y_nada_mas() {
    let db = base();
    let fill = |d: &mut store::Desk, card: u64, wa: &str| -> Res<u64> {
        let t = Thread {
            wa: wa.into(),
            card,
            seq: 1,
            ..d.begin()?
        };
        let m = Message {
            id: format!("wamid.{wa}"),
            file: Some(Media {
                id: "9".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        d.put(&t)?;
        d.say(t.id, 1, &m)?;
        d.keep(t.id, 1, b"foto")?;
        let mut late: Vec<Late> = d.state(LATE)?;
        late.push(Late::new(t.id, 1));
        d.set(LATE, &late)?;
        Ok(t.id)
    };
    let (a, b) = store::change(&db, |d| {
        Ok::<_, String>((fill(d, 7, "34600111222")?, fill(d, 8, "34600333444")?))
    })
    .expect("datos");
    let tx = db.begin_write().expect("escritura");
    assert_eq!(erase(&tx, 7), Ok(1));
    tx.commit().expect("guardado");
    assert!(store::thread(&db, a).expect("lectura").is_none());
    assert!(store::file(&db, a, 1).expect("lectura").is_none());
    assert_eq!(
        store::file(&db, b, 1).expect("lectura").as_deref(),
        Some(&b"foto"[..])
    );
    store::change(&db, |d| {
        assert_eq!(d.at("wa:34600111222")?, None);
        assert_eq!(d.at("m:wamid.34600111222")?, None);
        assert_eq!(d.at("wa:34600333444")?, Some((b, 0)));
        assert_eq!(d.state::<Vec<Late>>(LATE)?.len(), 1);
        d.drop(b)?;
        // Su número no se vuelve a dar.
        assert_eq!(d.begin()?.id, b + 1);
        Ok::<_, String>(())
    })
    .expect("comprobación");
}
#[test]
fn la_copia_lo_trae_todo() {
    let db = base();
    store::change(&db, |d| {
        let t = Thread {
            wa: "34600111222".into(),
            user: "ES.123".into(),
            card: 7,
            seq: 2,
            ..d.begin()?
        };
        d.put(&t)?;
        let wait = Message {
            id: "wamid.1".into(),
            state: Trip::Received,
            file: Some(Media {
                id: "55".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        d.say(1, 1, &wait)?;
        let sent = Message {
            out: true,
            text: "Va el «plano»".into(),
            ..Default::default()
        };
        d.say(1, 2, &sent)?;
        d.keep(1, 2, &[0, 255, 10, 13])
    })
    .expect("datos");
    let read = db.begin_read().expect("lectura");
    let lines: Vec<String> = backup(&read)
        .expect("copia")
        .collect::<Res<_>>()
        .expect("líneas");
    assert_eq!((lines.len() as u64, size(&read)), (4, Ok(4)));
    assert!(lines.iter().all(|l| !l.contains('\n')));
    let other = base();
    let tx = other.begin_write().expect("escritura");
    restore(&tx, lines.clone().into_iter().map(Ok)).expect("restaurada");
    tx.commit().expect("guardado");
    let read = other.begin_read().expect("lectura");
    let again: Vec<String> = backup(&read)
        .expect("copia")
        .collect::<Res<_>>()
        .expect("líneas");
    assert_eq!(lines, again);
    assert_eq!(
        store::file(&other, 1, 2).expect("archivo"),
        Some(vec![0, 255, 10, 13])
    );
    store::change(&other, |d| {
        assert_eq!(d.at("id:ES.123")?, Some((1, 0)));
        assert_eq!(d.at("m:wamid.1")?, Some((1, 1)));
        // Lo que faltaba por bajar sigue faltando.
        assert_eq!(d.state::<Vec<Late>>(LATE)?.len(), 1);
        Ok::<_, String>(())
    })
    .expect("índice");
}
#[test]
fn los_fallos_se_dicen_para_que_se_sepa_que_hacer() {
    let of = |code: i64| reason(&json!({"code": code, "message": "Invalid parameter"}));
    assert!(of(131047).contains("plantilla"));
    assert!(of(190).contains("caducado"));
    assert!(of(200).contains("permiso"));
    assert_eq!(
        of(999),
        "WhatsApp no ha querido mandarlo: «Invalid parameter»"
    );
    assert_eq!(reason(&Value::Null), "WhatsApp no ha querido mandarlo");
}
#[test]
fn solo_se_manda_lo_que_admite_whatsapp() {
    for (name, kind) in [
        ("Plano.PDF", Kind::Document),
        ("foto.jpeg", Kind::Image),
        ("nota.ogg", Kind::Audio),
        ("obra.mp4", Kind::Video),
    ] {
        assert_eq!(admitted(name).map(|a| a.0), Some(kind), "{name}");
    }
    for name in [
        "virus.exe",
        "foto.heic",
        "página.html",
        "sin_extension",
        "a.pdf.zip",
    ] {
        assert!(admitted(name).is_none(), "{name}");
    }
}
