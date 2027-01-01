use super::list::{Page, awaits};
use super::*;
/// Almacén en un archivo propio, que se borra al terminar.
struct Tmp(std::path::PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
fn temp(name: &str) -> (Tmp, Store) {
    let p = std::env::temp_dir().join(format!("almacen-{}-{name}.redb", std::process::id()));
    let _ = std::fs::remove_file(&p);
    let s = Store::open(&p).unwrap();
    (Tmp(p), s)
}
fn letter(pid: &str, mid: &str, from: &str, subject: &str, date: i64) -> Incoming {
    Incoming {
        pid: pid.into(),
        mid: mid.into(),
        folder: Role::Inbox,
        from: Addr::new("", from),
        subject: subject.into(),
        date,
        ..Default::default()
    }
}
fn put(s: &Store, a: u64, m: Incoming) -> Ingested {
    s.ingest(a, m, String::new(), String::new(), false, |_| None)
        .unwrap()
}
/// La ficha del mensaje, si quien consulta la ve.
fn card(r: &Row, cards: &Cards) -> u64 {
    if cards.known.as_ref().is_none_or(|k| k.contains(&r.contact)) {
        r.contact
    } else {
        0
    }
}
// Versión anterior del listado y de los contadores, sin optimizar: sirve de referencia.
fn list_ref(
    s: &Store,
    q: &Query,
    vis: &Vis,
    cards: &Cards,
    me: &str,
    skip: usize,
    limit: usize,
) -> Page {
    let Ok(idx) = s.idx.read() else {
        return Page {
            hits: vec![],
            total: 0,
        };
    };
    // Estado de cada conversación visible: tamaño, no leídos y último mensaje.
    struct Thread {
        count: u32,
        unread: u32,
        att: bool,
        star: bool,
        latest_in: bool,
        latest_date: i64,
        wait: bool,
        mine: bool,
        linked: bool,
    }
    let now = Utc::now().timestamp();
    let mut threads: HashMap<u64, Thread> = HashMap::new();
    for r in idx.rows.iter().filter(|r| vis.sees(r)) {
        if r.folder == SPAM || r.folder == TRASH {
            if !matches!(q.view, View::Spam | View::Trash) {
                continue;
            }
        }
        let t = threads.entry(r.thread).or_insert_with(|| Thread {
            count: 0,
            unread: 0,
            att: false,
            star: false,
            // Las filas llegan de la más reciente a la más antigua: la primera es la última.
            latest_in: !r.is(OUTBOUND),
            latest_date: r.date,
            wait: awaits(r, cards, now),
            mine: false,
            linked: false,
        });
        t.count += 1;
        t.unread += r.is(UNREAD) as u32;
        t.att |= r.is(ATT);
        t.star |= r.is(STAR);
        t.mine |= !me.is_empty() && &*r.assigned == me;
        t.linked |= card(r, cards) != 0;
    }
    // Un borrador a medias no cuenta como lo último: manda el mensaje más reciente que no lo sea.
    for (id, t) in &mut threads {
        let real = idx.rows.iter().filter(|r| r.thread == *id && vis.sees(r));
        let mut real = real.filter(|r| r.folder != DRAFTS).filter(|r| {
            r.folder != SPAM && r.folder != TRASH || matches!(q.view, View::Spam | View::Trash)
        });
        if let Some(r) = real.next() {
            t.latest_in = !r.is(OUTBOUND);
            t.latest_date = r.date;
            t.wait = awaits(r, cards, now)
        }
    }
    let waiting = |t: &Thread| t.wait;
    let follow = |t: &Thread| !t.latest_in && t.linked && now - t.latest_date > 3 * 86400;
    // Primer filtro: lo que se resuelve con el índice.
    let mut picked: Vec<usize> = Vec::new();
    let mut deep = super::list::Deep::default();
    for (i, r) in idx.rows.iter().enumerate() {
        if !vis.sees(r) || !Store::matches(q, r, cards) {
            continue;
        }
        let Some(t) = threads.get(&r.thread) else {
            continue;
        };
        let ok = match q.view {
            View::Waiting => waiting(t),
            View::FollowUp => follow(t),
            View::Mine => t.mine,
            _ => true,
        };
        if !ok || (q.waiting && !waiting(t)) {
            continue;
        }
        if !q.words.picks(&[&r.hay], "", "") {
            if !vis.read.contains(&r.account) {
                continue;
            }
            deep.insert(r.id, &r.hay);
        }
        picked.push(i);
    }
    let in_body = if deep.is_empty() {
        HashSet::new()
    } else {
        s.in_text(&q.words, &deep)
            .into_iter()
            .collect::<HashSet<u64>>()
    };
    let mut hits = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut total = 0;
    for i in picked {
        let r = &idx.rows[i];
        if deep.contains_key(&r.id) && !in_body.contains(&r.id) {
            continue;
        }
        if q.threads && !seen.insert(r.thread) {
            continue;
        }
        total += 1;
        if total <= skip || hits.len() >= limit {
            continue;
        }
        let t = &threads[&r.thread];
        hits.push(if q.threads {
            Hit {
                id: r.id,
                thread: r.thread,
                count: t.count,
                unread: t.unread,
                att: t.att,
                star: t.star,
                waiting: waiting(t),
            }
        } else {
            Hit {
                id: r.id,
                thread: r.thread,
                count: 1,
                unread: r.is(UNREAD) as u32,
                att: r.is(ATT),
                star: r.is(STAR),
                waiting: waiting(t) && r.date == t.latest_date,
            }
        });
    }
    Page { hits, total }
}
fn counts_ref(s: &Store, vis: &Vis, cards: &Cards, me: &str, account: u64) -> Counts {
    let mut c = Counts::default();
    let Ok(idx) = s.idx.read() else {
        return c;
    };
    let now = Utc::now().timestamp();
    let mut latest: HashSet<u64> = HashSet::new();
    let mut mine: HashSet<u64> = HashSet::new();
    let bump = |c: &mut Counts, v: View, unread: bool| {
        *c.total.entry(v.key()).or_default() += 1;
        if unread {
            *c.unread.entry(v.key()).or_default() += 1;
        }
    };
    for r in idx.rows.iter().filter(|r| vis.sees(r)) {
        let u = r.is(UNREAD);
        if r.folder == INBOX && u {
            *c.accounts.entry(r.account).or_default() += 1;
        }
        if account != 0 && r.account != account {
            continue;
        }
        match r.folder {
            INBOX => {
                bump(&mut c, View::Inbox, u);
                if u {
                    bump(&mut c, View::Unread, true);
                }
            }
            SENT => bump(&mut c, View::Sent, false),
            ARCHIVE => bump(&mut c, View::Archive, false),
            SPAM => bump(&mut c, View::Spam, u),
            TRASH => bump(&mut c, View::Trash, false),
            OTHER => {
                let d = c.dirs.entry((r.account, r.dir)).or_default();
                d.0 += 1;
                d.1 += u as u32;
            }
            _ => {}
        }
        // Igual que la vista «Todos los correos»: sin spam, papelera ni borradores.
        if r.folder == SPAM || r.folder == TRASH || r.folder == DRAFTS {
            continue;
        }
        bump(&mut c, View::All, false);
        if r.is(STAR) {
            bump(&mut c, View::Starred, false);
        }
        let cat = r.cat();
        if card(r, cards) != 0 {
            if cards.leads.contains(&card(r, cards)) {
                bump(&mut c, View::Leads, u);
            } else {
                bump(&mut c, View::Clients, u);
            }
        }
        if (card(r, cards) != 0 && cards.deals.contains(&card(r, cards))) || cat == Cat::Deal {
            bump(&mut c, View::Deals, u);
        }
        match cat {
            Cat::Quote | Cat::Accepted | Cat::Rejected => bump(&mut c, View::Quotes, u),
            Cat::Invoice => bump(&mut c, View::Invoices, u),
            Cat::Payment => bump(&mut c, View::Payments, u),
            Cat::Supplier => bump(&mut c, View::Suppliers, u),
            _ => {}
        }
        if card(r, cards) == 0 && !r.cat().automatic() && r.folder == INBOX && !r.is(OUTBOUND) {
            bump(&mut c, View::Unlinked, u);
        }
        if !me.is_empty() && &*r.assigned == me && mine.insert(r.thread) {
            bump(&mut c, View::Mine, true);
        }
        // Solo el último mensaje de cada conversación decide si está pendiente.
        if latest.insert(r.thread) {
            if awaits(r, cards, now) {
                bump(&mut c, View::Waiting, true);
            }
            if r.is(OUTBOUND) && card(r, cards) != 0 && now - r.date > 3 * 86400 {
                bump(&mut c, View::FollowUp, true);
            }
        }
    }
    c
}
#[test]
fn el_listado_rapido_da_lo_mismo_que_el_de_referencia() {
    let (_t, s) = temp("listado");
    let mut seed = 7u64;
    let mut die = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let now = Utc::now().timestamp();
    let words = ["presupuesto", "factura", "reunion", "obra"];
    let mut rows: Vec<Row> = (1..=600u64)
        .map(|id| Row {
            id,
            account: 1 + die(5),
            thread: 1 + die(260),
            date: now - die(90 * 86400) as i64,
            folder: die(7) as u8,
            flags: die(256) as u8,
            contact: if die(2) == 0 { 0 } else { 1 + die(30) },
            cat: die(Cat::ALL.len() as u64) as u8,
            dir: 1 + die(3) as u32,
            loose: false,
            assigned: ["", "ana", "luis"][die(3) as usize].into(),
            labels: ["", "vip", "vip\x01obra"][die(3) as usize].into(),
            hay: format!(
                "ana@x.es\x01b@y.es\x01{}\x01{}",
                words[die(4) as usize],
                words[die(4) as usize]
            )
            .into(),
        })
        .collect();
    rows.sort_by(|a, b| (b.date, b.id).cmp(&(a.date, a.id)));
    s.idx.write().unwrap().rows = rows;
    let set = |v: Vec<u64>| v.into_iter().collect::<Ids>();
    for round in 0..1500 {
        let vis = Vis {
            accounts: set((1..=5).filter(|_| die(4) > 0).collect()),
            full: set((1..=5).filter(|_| die(3) > 0).collect()),
            people: ["ana", "luis"]
                .iter()
                .filter(|_| die(2) == 0)
                .map(|x| x.to_string())
                .collect(),
            contacts: set((1..=30).filter(|_| die(3) == 0).collect()),
            read: set((1..=5).filter(|_| die(3) > 0).collect()),
        };
        let cards = Cards {
            leads: set((1..=30).filter(|_| die(2) == 0).collect()),
            deals: set((1..=30).filter(|_| die(3) == 0).collect()),
            known: (die(2) == 0).then(|| set((1..=30).filter(|_| die(3) > 0).collect())),
        };
        let me = ["", "ana", "luis"][die(3) as usize];
        let q = Query {
            view: View::EVERY[die(20) as usize],
            account: if die(3) == 0 { 1 + die(5) } else { 0 },
            dir: if die(8) == 0 { 1 + die(3) as u32 } else { 0 },
            words: if die(4) == 0 {
                search::Query::new(words[die(4) as usize])
            } else {
                Default::default()
            },
            unread: die(6) == 0,
            starred: die(8) == 0,
            att: die(8) == 0,
            waiting: die(6) == 0,
            kind: if die(6) == 0 { 1 + die(2) as u8 } else { 0 },
            label: if die(8) == 0 {
                "obra".into()
            } else {
                String::new()
            },
            threads: die(2) == 0,
            everywhere: die(3) == 0,
            ..Default::default()
        };
        let (skip, limit) = (die(40) as usize, 1 + die(60) as usize);
        let flat = |p: Page| {
            (
                p.total,
                p.hits
                    .iter()
                    .map(|h| (h.id, h.thread, h.count, h.unread, h.att, h.star, h.waiting))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            flat(s.list(&q, &vis, &cards, me, skip, limit)),
            flat(list_ref(&s, &q, &vis, &cards, me, skip, limit)),
            "vuelta {round}, vista {:?}",
            q.view
        );
        let (a, b) = (
            s.counts(&vis, &cards, me, q.account),
            counts_ref(&s, &vis, &cards, me, q.account),
        );
        assert_eq!((a.total, a.unread), (b.total, b.unread), "vuelta {round}");
        assert_eq!((a.accounts, a.dirs), (b.accounts, b.dirs), "vuelta {round}");
    }
}
#[test]
fn se_busca_en_todo_el_mensaje_se_escriba_como_se_escriba() {
    let (_t, s) = temp("buscar");
    let a = s.save_account(Account::default()).unwrap().id;
    // Con la tilde suelta y con letras que en español no se usan.
    let text = "Reunião com Joa\u{303}o sobre o c\u{153}ur. Llama al 612 34 56 78";
    let m = letter("1.1.1", "a@x", "begona@norte.example", "Año nuevo", 1);
    let id = s
        .ingest(
            a,
            m,
            String::new(),
            clean::search_text("", "", text, ""),
            false,
            |_| None,
        )
        .unwrap()
        .id;
    put(&s, a, letter("1.1.2", "b@x", "b@x.es", "Otro", 2));
    let vis = Vis {
        accounts: [a].into_iter().collect(),
        full: [a].into_iter().collect(),
        read: [a].into_iter().collect(),
        ..Default::default()
    };
    let find = |q: &str, vis: &Vis| -> Vec<u64> {
        let q = Query {
            words: search::Query::new(q),
            ..Default::default()
        };
        let page = s.list(&q, vis, &Cards::default(), "ana", 0, 10);
        page.hits.iter().map(|h| h.id).collect()
    };
    for q in [
        "joão",
        "CŒUR coeur",
        "612345678",
        "joao ano",
        "begoña +34 612 345 678",
    ] {
        assert_eq!(find(q, &vis), [id], "{q}");
    }
    assert!(find("joao otro", &vis).is_empty());
    // Quien ve la lista pero no puede abrir los mensajes no los encuentra por lo que dicen.
    let blind = Vis {
        read: Default::default(),
        ..vis.clone()
    };
    assert_eq!(find("begona", &blind), [id]);
    assert!(find("joao", &blind).is_empty() && find("joao begona", &blind).is_empty());
}
#[test]
fn los_numeros_borrados_no_se_reutilizan() {
    let (t, s) = temp("suelo");
    let a = s.save_account(Account::default()).unwrap().id;
    let first = put(&s, a, letter("1.1.1", "a@x", "a@x.es", "Uno", 1)).id;
    let last = put(&s, a, letter("1.1.2", "b@x", "b@x.es", "Dos", 2)).id;
    assert!(s.forget(a, "1.1.2").unwrap());
    let next = put(&s, a, letter("1.1.3", "c@x", "c@x.es", "Tres", 3)).id;
    assert!(next > last);
    while s.purge(a, false, 1).unwrap().0 > 0 {}
    while s.purge_keys(a, 10).unwrap() {}
    s.drop_account(a).unwrap();
    drop(s);
    // También después de reiniciar.
    let s = Store::open(&t.0).unwrap();
    let b = s.save_account(Account::default()).unwrap().id;
    assert!(b > a);
    let again = put(&s, b, letter("1.1.1", "a@x", "a@x.es", "Uno", 1)).id;
    assert!(again > next && again > first);
}
#[test]
fn una_cuenta_eliminada_no_reaparece_y_no_deja_su_direccion() {
    let (_t, s) = temp("retirada");
    assert!(!s.retired("ana@x.example"));
    s.retire("Ana@X.example", true).unwrap();
    assert!(s.retired("ana@x.example") && !s.retired("otra@x.example"));
    assert!(!s.meta(RETIRED).unwrap().contains("ana@"));
    s.retire("ana@x.example", false).unwrap();
    assert!(!s.retired("ana@x.example"));
}
#[test]
fn al_entrar_por_otro_sitio_cada_mensaje_vuelve_a_su_ficha() {
    let (_t, s) = temp("otro_sitio");
    let a = s.save_account(Account::default()).unwrap().id;
    let day = 1_766_000_000;
    let mail = |pid: &str, mid: &str, subject: &str, date| {
        letter(pid, mid, "ana@cliente.example", subject, date)
    };
    // Dos sin Message-ID, que solo se reconocen por lo que dicen, y uno que sí lo trae.
    let mut old = mail("INBOX:77", "", "Presupuesto web", day);
    old.text = "Hola, os escribo por la web".into();
    let one = put(&s, a, old).id;
    let two = put(&s, a, mail("INBOX:78", "", "Otra cosa", day + 40)).id;
    put(&s, a, mail("INBOX:79", "z@x", "Con cabeceras", day + 50));
    assert_eq!(s.unseat_all(a).unwrap(), 3);
    assert_eq!(s.unseat_all(a).unwrap(), 0);
    let mut loose = s.loose(a).unwrap();
    assert_eq!(loose.len(), 2);
    let mut new = mail("ab.9.77", "m1@cliente", "Presupuesto  web", day + 2);
    new.refs = vec!["m0@cliente".into()];
    new.meta = true;
    let i = adopt(&loose, &new).unwrap();
    assert_eq!(loose[i].id, one);
    s.repid(loose.swap_remove(i).id, &new.pid, "INBOX").unwrap();
    let done = put(&s, a, new);
    assert!(!done.fresh && done.id == one);
    let m = s.msg(one).unwrap().unwrap();
    assert_eq!((m.mid.as_str(), m.pid.as_str()), ("m1@cliente", "ab.9.77"));
    // El texto que ya había no se pierde porque solo hayan llegado las cabeceras.
    assert_eq!(s.body(one).unwrap().text, "Hola, os escribo por la web");
    // La respuesta entra en la misma conversación.
    let mut reply = mail("ab.9.90", "m2@cliente", "Re: Presupuesto web", day + 90);
    reply.irt = "m1@cliente".into();
    let r = put(&s, a, reply);
    assert_eq!(s.msg(r.id).unwrap().unwrap().thread, m.thread);
    // El otro sigue esperando al suyo.
    assert_eq!(
        s.loose(a).unwrap().iter().map(|l| l.id).collect::<Vec<_>>(),
        [two]
    );
}
#[test]
fn solo_se_adopta_sin_dudas() {
    let l = |id, date, from: &str, subject: &str| Loose {
        id,
        date,
        from: from.into(),
        subject: subject.into(),
    };
    let list = [
        l(1, 1000, "a@x.es", "Pedido"),
        l(2, 1200, "a@x.es", "Pedido"),
        l(3, 1000, "b@x.es", "Hola"),
    ];
    let find =
        |from: &str, subject: &str, date| adopt(&list, &letter("a.1.99", "", from, subject, date));
    // Dos con el mismo asunto a la misma hora: ninguno.
    assert_eq!(find("a@x.es", "Pedido", 1100), None);
    // Otro remitente, otro asunto o demasiado lejos en el tiempo: ninguno.
    assert_eq!(find("c@x.es", "Hola", 1000), None);
    assert_eq!(find("b@x.es", "Adiós", 1000), None);
    assert_eq!(find("b@x.es", "Hola", 5000), None);
    assert_eq!(find("B@x.es", "hola", 1500), Some(2));
}
#[test]
fn un_cambio_fallido_no_se_multiplica() {
    let (_t, s) = temp("cola");
    s.push_op(Op {
        msg: 1,
        what: Pending::Read,
        ..Default::default()
    })
    .unwrap();
    for n in 1..5 {
        let mut op = s.ops().unwrap().remove(0);
        op.tries = n;
        s.settle_op(&op, false).unwrap();
        assert_eq!(s.ops().unwrap().len(), 1);
    }
    let op = s.ops().unwrap().remove(0);
    assert_eq!(op.tries, 4);
    s.settle_op(&op, true).unwrap();
    assert!(s.ops().unwrap().is_empty());
}
/// Todos los textos que ha guardado alguna versión, y uno que ninguna conoce.
const OUTS: [&str; 10] = [
    "borrador",
    "programado",
    "enviando",
    "enviado",
    "comprobar",
    "fallido",
    "retenido",
    "cancelado",
    "",
    "aplazado",
];
#[test]
fn los_estados_se_guardan_con_el_texto_de_siempre() {
    fn same<T: Serialize + serde::de::DeserializeOwned>(line: serde_json::Value) {
        let read: T = serde_json::from_value(line.clone()).unwrap();
        let saved = serde_json::to_value(&read).unwrap();
        for (key, text) in line.as_object().unwrap() {
            assert_eq!(&saved[key], text, "{key}");
        }
    }
    use serde_json::json;
    for state in OUTS {
        same::<Out>(json!({"state": state}));
    }
    assert_eq!(OutState::TEXTS, OUTS[..8]);
    for kind in ["", "respuesta", "todos", "reenvio", "otro"] {
        same::<Out>(json!({"kind": kind}));
    }
    for state in [
        "ok",
        "error",
        "reconectar",
        "desconectada",
        "borrando",
        "",
        "x",
    ] {
        same::<Account>(json!({"state": state}));
    }
    for provider in ["gmail", "imap", "", "x"] {
        same::<Account>(json!({"provider": provider, "proto": "pop3", "files": "auto"}));
    }
    same::<Account>(json!({"proto": "", "files": "no"}));
    for what in ["leido", "noleido", "destacar", "nodestacar", "mover", "x"] {
        same::<Op>(json!({"what": what}));
    }
    same::<Msg>(json!({"cat": "promocion"}));
    same::<Msg>(json!({"cat": "de otra versión"}));
    assert!(!js(&Msg::default()).unwrap().contains("\"cat\""));
}
#[test]
fn una_copia_restaurada_no_deja_nada_por_salir() {
    let (_t, s) = temp("restaurar");
    let lines: Vec<String> = (1..)
        .zip(OUTS)
        .map(|(id, state)| format!("{{\"id\":{id},\"state\":\"{state}\"}}"))
        .collect();
    s.restore_lines(2, &lines).unwrap();
    for (id, before) in (1..).zip(OUTS) {
        let o = s.out(id).unwrap().unwrap();
        let pending = matches!(before, "programado" | "enviando");
        assert_eq!(o.state.text(), if pending { "retenido" } else { before });
        assert_eq!(o.error.is_empty(), !pending);
        // Solo sale lo que alguien ha vuelto a programar.
        assert!(
            s.move_out(id, &[OutState::Scheduled], |_| {})
                .unwrap()
                .is_none()
        );
    }
}
/// Gmail cambia el Message-ID de lo que se le entrega: el enviado se encuentra por el que lleva de
/// verdad, y una devolución que se apunta en la copia provisional pasa a la definitiva.
#[test]
fn el_enviado_que_cita_una_devolucion() {
    let (_tmp, s) = temp("devuelto");
    let sent = |pid: &str, mid: &str| Incoming {
        folder: Role::Sent,
        ..letter(pid, mid, "hola@x.example", "Hola", 1000)
    };
    let id = put(&s, 1, sent("g1", "del-crm@pulsepyme.crm")).id;
    let found =
        |a, mid: &str| -> Vec<u64> { s.sent_as(a, mid).unwrap().iter().map(|m| m.id).collect() };
    assert_eq!(found(1, "<del-crm@pulsepyme.crm>"), [id]);
    assert!(found(2, "del-crm@pulsepyme.crm").is_empty());
    let again = put(&s, 1, sent("g1", "de-verdad@mail.gmail.com"));
    assert!(!again.fresh && again.id == id);
    assert_eq!(found(1, "de-verdad@mail.gmail.com"), [id]);
    assert_eq!(s.msg(id).unwrap().unwrap().thread, id);
    // Lo que llega de fuera con ese identificador no es un enviado.
    put(
        &s,
        1,
        letter("g2", "ajeno@y.example", "ana@y.example", "Hola", 1001),
    );
    assert!(found(1, "ajeno@y.example").is_empty());
    // La copia provisional se funde con la definitiva sin perder lo que se sabía.
    let local = put(&s, 1, sent("local:7", "p@pulsepyme.crm")).id;
    let real = put(&s, 1, sent("INBOX.Sent:3", "otro@smtp.example")).id;
    let back = Return {
        a: "ana@y.example".into(),
        fate: Fate::Bounced,
        why: Why::NoAddress,
        ..Default::default()
    };
    s.edit(local, |m| m.returns.push(back.clone())).unwrap();
    s.absorb(real, local).unwrap();
    assert_eq!(s.msg(real).unwrap().unwrap().returns, [back]);
}
/// El aviso de devolución se lee junto al enviado del que habla, y arrastra solo lo que le responda.
#[test]
fn solo_el_informe_de_una_devolucion_deja_de_ser_un_adjunto() {
    // Una factura que manda un sistema automático sigue llevando su clip.
    let mut m = Msg {
        flags: ATT | UNREAD,
        cat: Cat::Notice,
        ..Default::default()
    };
    assert!(Row::of(&m).is(ATT));
    m.returns.push(Return::default());
    assert!(!Row::of(&m).is(ATT) && Row::of(&m).is(UNREAD) && m.is(ATT));
    m.flags |= OUTBOUND;
    assert!(Row::of(&m).is(ATT));
}
#[test]
fn un_aviso_pasa_a_la_conversacion_de_su_enviado() {
    let (_tmp, s) = temp("reunido");
    let sent = put(
        &s,
        1,
        letter("g1", "uno@x.example", "a@x.example", "Hola", 1),
    )
    .id;
    let other = put(
        &s,
        1,
        letter("g2", "dos@x.example", "b@x.example", "Otra", 2),
    )
    .id;
    let mut n = letter(
        "g3",
        "aviso@mx.example",
        "mailer-daemon@mx.example",
        "Undelivered",
        3,
    );
    n.refs = vec!["ajeno@z.example".into()];
    let notice = put(&s, 1, n).id;
    s.gather(notice, sent).unwrap();
    let thread = |id| s.msg(id).unwrap().unwrap().thread;
    assert_eq!((thread(notice), thread(other)), (thread(sent), other));
    assert_eq!(s.thread(thread(sent)).len(), 2);
    let mut re = letter("g4", "re@x.example", "c@x.example", "Re", 4);
    re.irt = "aviso@mx.example".into();
    let mut strange = letter("g5", "re2@x.example", "c@x.example", "Re", 5);
    strange.irt = "ajeno@z.example".into();
    let (re, strange) = (put(&s, 1, re).id, put(&s, 1, strange).id);
    assert_eq!(thread(re), thread(sent));
    assert_ne!(thread(strange), thread(sent));
    // De una cuenta a otra, no.
    let far = put(
        &s,
        2,
        letter("g6", "seis@x.example", "a@x.example", "Hola", 6),
    )
    .id;
    s.gather(far, sent).unwrap();
    assert_eq!(thread(far), far);
}
#[test]
fn las_claves_de_un_tipo_salen_solas() {
    let (_tmp, s) = temp("claves");
    for k in [
        "aviso:1",
        "aviso:20",
        "avisos",
        "ajustes",
        "rebote:a@x.example",
    ] {
        s.set_meta(k, "v").unwrap();
    }
    let keys: Vec<String> = s
        .metas("aviso:")
        .unwrap()
        .into_iter()
        .map(|x| x.0)
        .collect();
    assert_eq!(keys, ["aviso:1", "aviso:20"]);
}
#[test]
fn el_correo_de_un_contacto_borrado_se_va_y_no_vuelve() {
    let (_t, s) = temp("borrado");
    let account = |address: &str| {
        s.save_account(Account {
            address: address.into(),
            ..Default::default()
        })
        .unwrap()
        .id
    };
    let a = account("hola@empresa.example");
    let who = "marta@casa.example";
    let sent = |pid: &str, to: &[&str], date| Incoming {
        folder: Role::Sent,
        to: to.iter().map(|t| Addr::new("", t)).collect(),
        ..letter(pid, pid, "hola@empresa.example", "Va", date)
    };
    let own = put(&s, a, letter("1", "uno@x", who, "Hola", 100)).id;
    let linked = put(
        &s,
        a,
        letter("2", "dos@x", "su.hermana@casa.example", "Soy yo", 110),
    )
    .id;
    s.edit(linked, |m| m.contact = Some(7)).unwrap();
    let to_her = put(&s, a, sent("3", &[who], 120)).id;
    let shared = put(&s, a, sent("4", &[who, "luis@casa.example"], 130)).id;
    let quoted = put(&s, a, letter("5", "cinco@x", "luis@casa.example", who, 140)).id;
    let notice = put(
        &s,
        a,
        letter("6", "seis@x", "mailer@proveedor.example", "No llegó", 150),
    )
    .id;
    s.gather(notice, to_her).unwrap();
    s.edit(notice, |m| m.about = to_her).unwrap();
    s.edit_body(own, |b| {
        b.atts.push(Att {
            sha: "abc".into(),
            ..Default::default()
        })
    })
    .unwrap();
    let out = |contact, state, origin| {
        s.save_out(Out {
            account: a,
            contact,
            state,
            origin,
            ..Default::default()
        })
        .unwrap()
        .id
    };
    let draft = out(Some(7), OutState::Draft, 0);
    let other = out(None, OutState::Draft, own);
    s.push_op(Op {
        account: a,
        msg: own,
        ..Default::default()
    })
    .unwrap();

    // Sin su dirección, porque la tiene también otra ficha, solo cuenta lo vinculado.
    assert_eq!(s.trail(7, "").unwrap().msgs, [linked]);
    let t = s.trail(7, who).unwrap();
    assert_eq!(t.msgs, [own, linked, to_her, notice]);
    assert_eq!((t.outs.as_slice(), t.sending), (&[draft][..], false));
    let shas = s.erase(&t, who, 1000).unwrap();
    assert_eq!(shas, HashSet::from(["abc".to_owned()]));
    for id in &t.msgs {
        assert!(s.msg(*id).unwrap().is_none());
    }
    for id in [shared, quoted] {
        assert!(s.msg(id).unwrap().is_some());
    }
    assert_eq!(s.trail(7, who).unwrap(), Trail::default());
    assert!(s.out(draft).unwrap().is_none() && s.ops().unwrap().is_empty());
    assert_eq!(s.out(other).unwrap().unwrap().origin, 0);

    let here = |m: &Incoming| s.buried("hola@empresa.example", m);
    // El mismo, aunque esté ya en otra carpeta y con otro número.
    assert!(here(&letter(
        "99",
        "dos@x",
        "su.hermana@casa.example",
        "Soy yo",
        110
    )));
    // Uno suyo que no se había descargado, y en cualquier buzón.
    assert!(here(&letter(
        "50",
        "viejo@x",
        "MARTA@casa.example",
        "De antes",
        20
    )));
    assert!(s.buried("otra@empresa.example", &sent("51", &[who], 20)));
    // Lo que escriba desde ahora entra como lo de cualquiera, y lo de otros también.
    assert!(!here(&letter("52", "nuevo@x", who, "Hola otra vez", 1001)));
    assert!(!here(&sent("53", &[who, "luis@casa.example"], 20)));
    assert!(!here(&letter(
        "54",
        "otro@x",
        "su.hermana@casa.example",
        "Otra cosa",
        20
    )));
}
