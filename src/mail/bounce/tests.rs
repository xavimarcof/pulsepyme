use super::super::mime;
use super::super::store::{Addr, Att};
use super::notice::{reason, report};
use super::provider::Refused;
use super::*;
use std::time::{Duration, Instant};

macro_rules! aviso {
    ($name:literal) => {
        include_str!(concat!("avisos/", $name, ".eml"))
    };
}
/// Lo leído, igual con los finales de línea de un archivo que con los del correo.
fn leer(texto: &str) -> Notice {
    let n = notice::read(texto.as_bytes());
    assert_eq!(notice::read(texto.replace('\n', "\r\n").as_bytes()), n);
    n
}
fn uno(texto: &str) -> (Notice, Verdict) {
    let n = leer(texto);
    assert_eq!(n.people.len(), 1, "{n:?}");
    let v = n.people[0].clone();
    (n, v)
}

#[test]
fn google() {
    let (n, v) = uno(aviso!("google"));
    // El de su cabecera: ni lo que cita la conversación ni lo que diga el cuerpo.
    assert_eq!(
        n.ids,
        ["CAF0001abcdef=presupuesto-de-la-web@mail.gmail.com"]
    );
    assert_eq!(v.who, ["rosa.marin@optica-mirada.example"]);
    assert_eq!(
        (v.fate, v.why, v.code.as_str()),
        (Fate::Bounced, Why::NoAddress, "5.1.1")
    );
    assert!(v.detail.starts_with("550 5.1.1 <rosa.marin@"));
    // Sin el correo devuelto, vale el que cita la cabecera: el último de la conversación.
    let (n, v) = uno(aviso!("google_dominio"));
    assert_eq!(n.ids, ["dos@mail.gmail.com"]);
    assert_eq!((v.fate, v.why), (Fate::Bounced, Why::NoDomain));
}
#[test]
fn postfix() {
    let n = leer(aviso!("postfix"));
    assert_eq!(n.ids, ["0123456789abcdef01234567.42@crm.mostrador"]);
    let who: Vec<_> = n
        .people
        .iter()
        .map(|v| (v.who[0].as_str(), v.why))
        .collect();
    assert_eq!(
        who,
        [
            ("luis@gestoria-pardo.example", Why::Full),
            ("ana@ferreteria-soler.example", Why::Reputation)
        ]
    );
    let (n, v) = uno(aviso!("postfix_retraso"));
    assert_eq!(n.ids, ["retraso.7@crm.mostrador"]);
    assert_eq!((v.fate, v.until), (Fate::Delayed, 1_798_362_732));
    let (_, v) = uno(aviso!("entregado"));
    assert_eq!(v.fate, Fate::Delivered);
}
#[test]
fn hostinger() {
    let (n, v) = uno(aviso!("hostinger"));
    assert_eq!(n.ids, ["9f8e7d6c5b4a@smtp.hostinger.example"]);
    assert_eq!(v.who, ["rosa@optica-mirda.example"]);
    assert_eq!((v.fate, v.why), (Fate::Bounced, Why::NoDomain));
}
#[test]
fn exim() {
    // Sin informe: solo la cabecera y el texto.
    let n = leer(aviso!("exim"));
    assert_eq!(n.ids, ["exim.9@crm.mostrador"]);
    let who: Vec<_> = n
        .people
        .iter()
        .map(|v| (v.who[0].as_str(), v.fate, v.why, v.code.as_str()))
        .collect();
    assert_eq!(
        who,
        [
            (
                "noexiste@cliente.example",
                Fate::Bounced,
                Why::NoAddress,
                "550"
            ),
            ("otra@cliente.example", Fate::Bounced, Why::Large, "5.3.4")
        ]
    );
    // Una dirección que reenvía a otra: vale la que se escribió, con sus signos, y se sabe que falla la otra.
    let (n, v) = uno(aviso!("exim_informe"));
    assert_eq!(n.ids, ["informe.3@crm.mostrador"]);
    assert!(v.who.contains(&"ana+web@cliente.example".to_owned()));
    assert_eq!(v.onward, ["otro-buzon@cliente.example"]);
    assert_eq!((v.why, v.code.as_str()), (Why::NoAddress, "5.1.1"));
}
#[test]
fn si_reenvia_a_otra_la_primera_existe() {
    let n = report(
        "Original-Recipient: rfc822;ana@x.example\nFinal-Recipient: rfc822;vieja@y.example\nAction: failed\nStatus: 5.1.1\n\nFinal-Recipient: rfc822;Luis@x.example\nOriginal-Recipient: rfc822;luis@x.example\nAction: failed\nStatus: 5.1.1\n\nOriginal-Recipient: rfc822;vieja@y.example\nFinal-Recipient: rfc822;vieja@y.example\nAction: failed\nStatus: 5.1.1\n",
    );
    let why = |a: &str| about(&n, a, 1).map(|r| r.why);
    assert_eq!(why("ana@x.example"), Some(Why::Onward));
    assert!(!Why::Onward.dead());
    // La misma, escrita de otra forma, no es otra.
    assert_eq!(why("luis@x.example"), Some(Why::NoAddress));
    // Y si también se escribió a la que falla, de ella se dice lo suyo.
    assert_eq!(why("vieja@y.example"), Some(Why::NoAddress));
    assert_eq!(why("eva@x.example"), None);
}
#[test]
fn exchange() {
    let (n, v) = uno(aviso!("exchange"));
    assert_eq!(
        n.ids,
        ["DB9PR00MB0001A1B2C3@DB9PR00MB0001.eurprd00.prod.outlook.example"]
    );
    assert_eq!((v.fate, v.why), (Fate::Bounced, Why::NoAddress));
}
#[test]
fn motivos() {
    for (status, said, why) in [
        ("5.1.2", "", Why::NoDomain),
        (
            "5.2.1",
            "550 5.2.1 The email account that you tried to reach is disabled",
            Why::NoAddress,
        ),
        (
            "4.2.2",
            "452 4.2.2 The email account that you tried to reach is over quota",
            Why::Full,
        ),
        (
            "5.0.0",
            "550 5.7.26 Unauthenticated email from talleres.example is not accepted",
            Why::Reputation,
        ),
        (
            "5.7.0",
            "552 5.7.0 This message was blocked because its content presents a potential security issue",
            Why::Content,
        ),
        (
            "5.7.1",
            "550 5.7.1 Message rejected as spam by Content Filtering",
            Why::Content,
        ),
        (
            "5.4.1",
            "550 5.4.1 Recipient address rejected: Access denied",
            Why::NoAddress,
        ),
        (
            "5.7.1",
            "554 5.7.1 <a@b.example>: Recipient address rejected: Access denied",
            Why::Unknown,
        ),
        (
            "5.5.0",
            "550 Requested action not taken: mailbox unavailable",
            Why::NoAddress,
        ),
        (
            "5.7.1",
            "550 Requested action not taken: mailbox unavailable, on our block list",
            Why::Reputation,
        ),
        ("5.0.0", "552 Requested mail action aborted", Why::Full),
        (
            "5.2.3",
            "552 5.2.3 Message size exceeds fixed maximum message size",
            Why::Large,
        ),
        ("5.4.7", "delivery time expired", Why::Unknown),
        ("", "", Why::Unknown),
        // Un nombre no es una explicación.
        (
            "5.0.0",
            "550 <info@contenidos-spam.example> user unknown at mx.blacklisted.example",
            Why::NoAddress,
        ),
        (
            "5.0.0",
            "550 rejected by mx.contentfilter.example",
            Why::Unknown,
        ),
    ] {
        assert_eq!(reason(status, said).0, why, "{status} {said}");
    }
}
#[test]
fn un_correo_normal_no_dice_nada() {
    let n = leer(
        "From: ana@cliente.example\nIn-Reply-To: <x@crm.mostrador>\nSubject: Re: Hola\n\nMe llegó bien.\n",
    );
    assert!(n.people.is_empty());
    for raro in [
        "",
        "\n",
        "\r\n\r\n",
        "sin cabeceras",
        ":",
        "Content-Type: multipart/report\n\n--\n--\n",
    ] {
        assert!(leer(raro).people.is_empty(), "{raro:?}");
    }
    assert!(notice::read(&[0xff; 5000]).people.is_empty());
}
#[test]
fn los_avisos_hostiles_tienen_tope() {
    let t = Instant::now();
    // Miles de destinatarios.
    let uno =
        |i| format!("Final-Recipient: rfc822; u{i}@x.example\nAction: failed\nStatus: 5.1.1\n\n");
    let miles: String = (0..20_000).map(uno).collect();
    assert_eq!(report(&miles).people.len(), 100);
    let lista: Vec<_> = (0..20_000).map(|i| format!("u{i}@x.example")).collect();
    let lineas = "x\n".repeat(200_000);
    let n = leer(&format!(
        "X-Failed-Recipients: {}\n\n{lineas}",
        lista.join(",")
    ));
    assert_eq!(n.people.len(), 100);
    // Partes dentro de partes, sin fin.
    let mut hondo = String::new();
    for i in 0..30_000 {
        hondo += &format!("Content-Type: multipart/mixed; boundary=\"b{i:05}\"\n\n--b{i:05}\n");
    }
    assert_eq!(leer(&hondo), Notice::default());
    let ancho = format!(
        "Content-Type: multipart/mixed; boundary=b\n\n{}",
        "--b\nContent-Type: message/delivery-status\n\n".repeat(50_000)
    );
    assert_eq!(leer(&ancho), Notice::default());
    // Una línea enorme y cabeceras sin fin.
    leer(&"a".repeat(4 << 20));
    leer(&"To: a@b.example\n".repeat(200_000));
    leer(&format!(
        "References: {}\n\n",
        "<a@b.example> ".repeat(100_000)
    ));
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
/// En un hilo con la pila de un hilo corriente, o menos: lo que se llame a sí mismo sin fin la desborda.
fn con_poca_pila(f: impl FnOnce() + Send + 'static) {
    let hilo = std::thread::Builder::new().stack_size(256 << 10);
    hilo.spawn(f).unwrap().join().unwrap()
}
#[test]
fn una_cabecera_con_espacios_no_esconde_otra() {
    // Un lector ve texto y otro, partes dentro de partes: con 2.500, el segundo desbordaba la pila.
    con_poca_pila(|| {
        for (niveles, salto) in [(2_500, "\n"), (2_500, "\r\n"), (60_000, "\n")] {
            let mut hondo = String::from("From: mailer-daemon@x.example\n");
            for i in 0..niveles {
                hondo += &format!(
                    "Content-Type : text/plain\nContent-Type:multipart/a;boundary=b{i:05}\n\n--b{i:05}\n"
                );
            }
            notice::read(hondo.replace('\n', salto).as_bytes());
            // Con la primera por detrás, y con las dos iguales.
            notice::read(hondo.replace("Content-Type : text/plain\n", "").as_bytes());
        }
        assert!(mime::open(b"Content-Type\t: TEXT/Html\n\nx").1[0].mime == "text/html");
    });
}
#[test]
fn ningun_aviso_deformado_lo_tumba_ni_lo_entretiene() {
    con_poca_pila(|| {
        const TROZOS: [&str; 46] = [
            "Content-Type: multipart/report; boundary=b\n",
            "Content-Type : text/plain\n",
            "Content-Type\t:multipart/mixed;boundary=\"b\"\n",
            "content-type:multipart/digest;boundary=c\n",
            "Content-Type: multipart/alternative; boundary*0=\"a\"; boundary*1=\"b\"\n",
            "Content-Type: text/plain; charset=utf-7; charset*=x''%00\n",
            "Content-Type: message/delivery-status\n",
            "Content-Type: message/rfc822; charset=\"=?utf-8?q?\"\n",
            "Content-Type: multipart/x; boundary=\n",
            "Content-Type: ; ; =;*0=;*=\n",
            "Content-Type:",
            "Content-Transfer-Encoding: base64\n",
            "Content-Transfer-Encoding: QUOTED-PRINTABLE\n",
            "Content-Transfer-Encoding : x-uuencode\n",
            " \tboundary=b;\n",
            "\t\n",
            "\n",
            "\r\n",
            "\n\n",
            "--b\n",
            "--b\r\n",
            "--b--\n",
            "--b",
            "--c\n",
            "--ab\n",
            "--\n",
            "Final-Recipient: rfc822; ana@x.example\n",
            "Original-Recipient: rfc822;ana+2Bweb@x.example\n",
            "Final-Recipient :;;;<>\n",
            "Action: failed\n",
            "Action:\n",
            "Status: 5.1.1\n",
            "Status: ....\n",
            "Diagnostic-Code: smtp; 550 5.1.1 =?iso-8859-1?q?=F1?=\n",
            "Will-Retry-Until: Sun, 99 Foo 99999999999 25:61:61 +9999\n",
            "Will-Retry-Until: 1 Jan 4000000000 1:1:1 -2400\n",
            "X-Failed-Recipients: a@b.example,,,<b@c.example>\n",
            "Message-ID: <x@crm.mostrador>\n",
            "Message-ID: <<<>>> @ <a|b@c>\n",
            "References: <a@b> <a@b>\n",
            "Subject: =?=?=??=?utf-8?b?====?= =?utf-8?q?=C3?=\n",
            "TWVuc2FqZQ==\nTWVu=c2Fq\n",
            "=C3=\n=ZZ=\n",
            "ñ\u{202e}\u{0}",
            ":::\n",
            "=?=?",
        ];
        // Un azar que se puede repetir (xorshift).
        let mut azar = 0x9e37_79b9_7f4a_7c15u64;
        let mut hasta = move |n: usize| {
            azar ^= azar << 13;
            azar ^= azar >> 7;
            azar ^= azar << 17;
            (azar % n as u64) as usize
        };
        let (todo, mut peor) = (Instant::now(), Duration::ZERO);
        for vuelta in 0..12_000 {
            let mut raw = vec![];
            // Uno de cada tantos es largo, y repite mucho lo mismo.
            let largo = if vuelta % 400 == 0 { 20_000 } else { 60 };
            while raw.len() < 200_000 && raw.len() < largo * 40 && hasta(40) != 0 {
                let trozo = TROZOS[hasta(TROZOS.len())];
                for _ in 0..if hasta(12) == 0 { 1 + hasta(largo) } else { 1 } {
                    raw.extend_from_slice(trozo.as_bytes())
                }
                // Un byte cualquiera, donde caiga.
                if hasta(6) == 0 {
                    let i = hasta(raw.len());
                    raw[i] = hasta(256) as u8
                }
            }
            let uno = Instant::now();
            let n = notice::read(&raw);
            assert!(n.people.len() <= 100 && n.ids.len() <= 5);
            notice::report(&String::from_utf8_lossy(&raw));
            let (head, leaves) = mime::open(&raw);
            assert!(leaves.len() <= 61);
            for k in ["subject", "content-type", "references", "message-id"] {
                mime::shown(&head, k);
            }
            peor = peor.max(uno.elapsed());
        }
        assert!(peor.as_secs() < 3, "el peor, {peor:?}");
        assert!(todo.elapsed().as_secs() < 90, "todos, {:?}", todo.elapsed());
        eprintln!(
            "12.000 avisos en {:?}; el que más, {peor:?}",
            todo.elapsed()
        );
    });
}
#[test]
fn las_cabeceras_enormes_se_leen_solo_hasta_un_tope() {
    let t = Instant::now();
    // Cada una haría dar a la biblioteca millones de vueltas.
    for v in [
        " =?".repeat(80_000) + &"?=a".repeat(80_000),
        "=?".repeat(100_000),
        (0..30_000).map(|i| format!(";p{i}*0*=x")).collect(),
        "\"".repeat(200_000),
    ] {
        for k in ["Subject", "From", "Content-Type", "References"] {
            let raw = format!("{k}: {v}\n\nx");
            notice::read(raw.as_bytes());
            mime::shown(&mime::head(raw.as_bytes()), &k.to_lowercase());
        }
    }
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
}
#[test]
fn se_descodifica_aunque_venga_cortado() {
    let de = |cod: &str, juego: &str, texto: &str| {
        let raw =
            format!("Content-Type: text/plain{juego}\nContent-Transfer-Encoding: {cod}\n\n{texto}");
        mime::open(raw.as_bytes()).1[0].content()
    };
    let utf = "; charset=utf-8";
    assert_eq!(de("BASE64", utf, "SG9sYSwgQW5h\nw7E="), "Hola, Anañ");
    assert_eq!(de("base64", utf, "SG9sYSwgQW5"), "Hola, An");
    assert_eq!(de("base64", utf, "S!G9*sY\r\nQ==basura"), "Hola");
    assert_eq!(
        de("quoted-printable", "; charset=iso-8859-1", "a=F1o=\n s"),
        "año s"
    );
    assert_eq!(de("7bit", utf, "mañana"), "mañana");
    assert_eq!(de("rara", utf, "igual"), "igual");
    // Cabeceras sin codificar, en latín 1, y con las palabras codificadas.
    let f = mime::head(b"Subject: a\xf1o\nFrom: =?utf-8?q?Bego=C3=B1a?=\n <b@x.example>\n\n");
    assert_eq!(mime::shown(&f, "subject").as_deref(), Some("año"));
    assert_eq!(
        mime::shown(&f, "from").as_deref(),
        Some("Begoña <b@x.example>")
    );
}
#[test]
fn al_llenarse_se_deja_antes_lo_que_no_habla_de_ningun_envio() {
    let w = |tries, cites, read| Wait {
        tries,
        cites,
        read,
        ..Default::default()
    };
    let lista = |n: usize, w: Wait| (0..n).map(move |i| (format!("{}-{i}", w.rank()), w));
    // El verdadero, recién llegado, y cientos de falsos: sin leer aún, no sobra nadie.
    let mut l: Vec<_> = lista(1, w(0, true, false))
        .chain(lista(900, w(0, false, false)))
        .collect();
    assert_eq!(surplus(&l), None);
    // Según se leen, los falsos dejan sitio; primero, los que más veces se han mirado.
    l.extend(lista(300, w(1, false, true)));
    assert_eq!(surplus(&l), None);
    l.push(("viejo".into(), w(4, false, true)));
    assert_eq!(surplus(&l), Some("viejo"));
    // Aunque lleguen miles, el que cita un envío es el último.
    let mut l: Vec<_> = lista(1, w(6, true, true))
        .chain(lista(WAITING, w(0, false, false)))
        .collect();
    assert!(surplus(&l).unwrap().starts_with("1-"));
    l.retain(|(_, w)| w.cites);
    assert_eq!(surplus(&l), None);
}
#[test]
fn lo_que_dice_el_servidor_se_recorta_y_se_escapa() {
    let texto = format!(
        "Final-Recipient: rfc822; ana@x.example\nAction: failed\nStatus: 5.0.0\nDiagnostic-Code: smtp; 550 <script>alert(1)</script>\u{202e}\u{7}{}\n",
        "z".repeat(5000)
    );
    let v = report(&texto).people.remove(0);
    assert_eq!(v.detail.chars().count(), 300);
    assert!(!v.detail.contains(['\u{202e}', '\u{7}']));
    let list = [Return {
        a: "ana@x.example".into(),
        fate: v.fate,
        detail: v.detail,
        ..Default::default()
    }];
    let html = notes(&Me::default(), &list, &[], "");
    assert!(html.contains("&lt;script&gt;") && !html.contains("<script>"));
}
#[test]
fn que_puede_ser_un_aviso() {
    let de = |a: &str, folder, mime: &str| {
        let m = Incoming {
            from: Addr::new("", a),
            folder,
            atts: vec![Att {
                mime: mime.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let x = Arrival::of(&m);
        (x.notice, x.heard)
    };
    let pdf = "application/pdf";
    assert_eq!(
        de("MAILER-DAEMON@mx.example", Role::Inbox, pdf),
        (true, false)
    );
    assert_eq!(de("", Role::Archive, pdf), (true, false));
    assert!(automatic("MAILER-DAEMON@Mx.Example") && !automatic("ana@postmaster.example"));
    // Ni en spam ni en la papelera se cree a nadie.
    for lugar in [Role::Spam, Role::Trash] {
        assert_eq!(de("MAILER-DAEMON@mx.example", lugar, pdf).0, false);
        assert_eq!(
            de("ana@x.example", lugar, "message/delivery-status").0,
            false
        );
    }
    assert_eq!(
        de(
            "bounce@x.example",
            Role::Inbox,
            "Message/Delivery-Status; x=1"
        ),
        (true, true)
    );
    assert_eq!(de("ana@x.example", Role::Inbox, pdf), (false, true));
    assert_eq!(de("ana@x.example", Role::Spam, pdf), (false, false));
    assert_eq!(de("ana@x.example", Role::Sent, pdf), (false, false));
}
#[test]
fn una_persona_que_adjunta_un_aviso_sigue_siendo_una_persona() {
    let de = |a: &str, text: &str, html: &str| {
        let m = Incoming {
            from: Addr::new("", a),
            text: text.into(),
            html: html.into(),
            atts: vec![Att {
                mime: "message/delivery-status".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let x = Arrival::of(&m);
        (x.notice, x.notice(), x.heard)
    };
    // Se mira por si habla de un envío, pero para la revisión es un correo suyo.
    let suyo = (true, false, true);
    assert_eq!(de("ana@x.example", "Mira lo que me sale", ""), suyo);
    assert_eq!(de("ana@x.example", " ", "<p>Mira&nbsp;esto</p>"), suyo);
    // Sin decir nada propio, o si lo firma un servidor, es un aviso.
    let aviso = (true, true, true);
    assert_eq!(de("informes@x.example", "\n", "<p>&nbsp;</p>"), aviso);
    for robot in ["", "postmaster@x.example", "Mailer-Daemon@x.example"] {
        assert_eq!(de(robot, "Undelivered mail", ""), (true, true, false));
    }
}
#[test]
fn un_retraso_se_actualiza_y_un_rebote_no() {
    let r = |fate, at| Return {
        a: "ana@x.example".into(),
        fate,
        at,
        ..Default::default()
    };
    let mut l = vec![];
    // Un acuse de recibo sin retraso no es noticia.
    assert!(!Return::merge(&mut l, r(Fate::Delivered, 1)) && l.is_empty());
    assert!(Return::merge(&mut l, r(Fate::Delayed, 10)));
    assert!(!Return::merge(&mut l, r(Fate::Delayed, 20)) && l[0].at == 20);
    assert!(!Return::merge(&mut l, r(Fate::Delivered, 15)) && l[0].fate == Fate::Delayed);
    assert!(Return::merge(&mut l, r(Fate::Delivered, 30)) && l[0].fate == Fate::Delivered);
    assert!(Return::merge(&mut l, r(Fate::Bounced, 25)) && l[0].fate == Fate::Bounced);
    assert!(!Return::merge(&mut l, r(Fate::Delivered, 90)) && l[0].at == 25);
    assert_eq!(l.len(), 1);
}
#[test]
fn el_rechazo_al_enviar() {
    let no = |a: &str, code, text: &str| Refused {
        a: a.into(),
        code,
        text: text.into(),
    };
    let refused = vec![
        no("ana@x.example", 550, "5.1.1 User unknown"),
        no("luis@x.example", 451, "4.7.1 Greylisted"),
        no("intruso@x.example", 550, "5.1.1 User unknown"),
    ];
    let mut f = Fail {
        code: "invalid".into(),
        refused,
        ..Default::default()
    };
    let to = ["ana@x.example", "luis@x.example"];
    let list = turned_down(&f, &to);
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].why, list[0].code.as_str()),
        (Why::NoAddress, "5.1.1")
    );
    let o = Out {
        to: vec![
            Addr::new("", "ana@x.example"),
            Addr::new("", "luis@x.example"),
        ],
        ..Default::default()
    };
    assert_eq!(
        explain(&o, &list).unwrap(),
        "El correo no ha salido para nadie. ana@x.example: la dirección no existe. Corrígelo y vuelve a enviarlo."
    );
    assert_eq!(explain(&o, &[]), None);
    // Con la contraseña caducada, el servidor los rechaza a todos: no es culpa de ellos.
    f.code = "auth".into();
    assert!(turned_down(&f, &to).is_empty());
}
/// A quién no le ha llegado, y a quién se le ha vuelto a enviar.
fn vuelta(a: &str, fate: Fate, again: u64) -> Return {
    Return {
        a: a.into(),
        fate,
        why: Why::NoAddress,
        again,
        until: if fate == Fate::Delayed {
            now() + DAY
        } else {
            0
        },
        ..Default::default()
    }
}
#[test]
fn la_etiqueta_dice_lo_que_mas_importa() {
    let (no, tarda) = (Fate::Bounced, Fate::Delayed);
    for (list, seen) in [
        (
            vec![vuelta("a@x", no, 0), vuelta("b@x", tarda, 0)],
            "bad'>Rebotado<",
        ),
        (
            vec![vuelta("a@x", no, 7), vuelta("b@x", tarda, 0)],
            "warn'>Retrasado<",
        ),
        (vec![vuelta("a@x", no, 7)], "'>Rebotado, reenviado<"),
        (vec![vuelta("a@x", Fate::Delivered, 0)], ""),
        (vec![], ""),
    ] {
        let t = tag(&list);
        assert!(t.contains(seen) && t.is_empty() == seen.is_empty(), "{t}");
    }
    // Un retraso del que ya no se sabe nada no se enseña.
    let mut old = vuelta("a@x", tarda, 0);
    old.until = now() - 1;
    assert_eq!(tag(&[old]), "");
}
#[test]
fn se_dice_a_quien_no_y_a_quien_si() {
    let me = Me::default();
    let no = |a: &str| vuelta(a, Fate::Bounced, 0);
    let t = notes(&me, &[no("pepe@x.es")], &["luis@y.es", "eva@z.es"], "");
    assert!(t.contains("No ha llegado a pepe@x.es: esa dirección no existe."));
    assert!(t.contains("A luis@y.es y eva@z.es sí se les ha enviado"));
    assert!(!notes(&me, &[no("pepe@x.es")], &[], "").contains("sí se"));
    let many: Vec<Return> = (0..12).map(|n| no(&format!("a{n}@x.es"))).collect();
    let t = notes(&me, &many, &["1", "2", "3", "4", "5"], "");
    // Doce por lo mismo son una frase, no doce: las direcciones van plegadas y el botón queda a mano.
    assert_eq!(t.matches("class=mfno").count(), 1, "{t}");
    assert!(t.contains("No ha llegado a 12 personas: esas direcciones no existen."));
    assert!(t.contains("<summary>Ver quiénes son</summary>") && t.contains("<li>a11@x.es</li>"));
    assert!(t.contains("A los otros 5 sí"));
    // Dos motivos, dos frases.
    let mut full = no("eva@z.es");
    full.why = Why::Full;
    let t = notes(&me, &[no("pepe@x.es"), full, no("ana@x.es")], &[], "");
    assert!(t.contains("No ha llegado a pepe@x.es ni a ana@x.es: esas direcciones no existen."));
    assert!(t.contains(&format!("No ha llegado a eva@z.es: {}.", Why::Full.told())));
    assert_eq!(
        notes(&me, &[vuelta("a@x", Fate::Delivered, 0)], &["a@x"], ""),
        ""
    );
}
#[test]
fn en_una_frase() {
    let said = alerts::said;
    let no = |a: &str| vuelta(a, Fate::Bounced, 0);
    assert_eq!(
        said(&[no("a@x")]).as_deref(),
        Some("No ha llegado a a@x: esa dirección no existe")
    );
    assert_eq!(
        said(&[no("a@x"), no("b@x"), vuelta("c@x", Fate::Bounced, 3)]).as_deref(),
        Some("No ha llegado a a@x ni a b@x: esas direcciones no existen")
    );
    assert_eq!(
        said(&[no("a@x"), no("b@x"), no("c@x")]).as_deref(),
        Some("No ha llegado a a@x, b@x ni a c@x: esas direcciones no existen")
    );
    let many: Vec<Return> = (0..6).map(|n| no(&format!("a{n}@x"))).collect();
    assert_eq!(
        said(&many).as_deref(),
        Some("No ha llegado a 6 personas: esas direcciones no existen")
    );
    // Si no es por lo mismo, no se da un motivo que no vale para todas.
    let mut full = no("b@x");
    full.why = Why::Full;
    assert_eq!(
        said(&[no("a@x"), full]).as_deref(),
        Some("No ha llegado a a@x ni a b@x")
    );
    assert_eq!(said(&[vuelta("a@x", Fate::Delayed, 0)]), None);
}
#[test]
fn el_boton_dice_lo_que_toca_hacer() {
    let con = |why: Why| {
        let mut r = vuelta("a@x", Fate::Bounced, 0);
        r.why = why;
        r
    };
    assert_eq!(verb([con(Why::NoAddress)].iter()), "Corregir y reenviar");
    assert_eq!(verb([con(Why::Content)].iter()), "Corregir y reenviar");
    // Con el buzón lleno no hay nada que corregir.
    assert_eq!(verb([con(Why::Full)].iter()), "Volver a enviar");
    assert_eq!(
        verb([con(Why::Full), con(Why::NoAddress)].iter()),
        "Corregir y reenviar"
    );
}
