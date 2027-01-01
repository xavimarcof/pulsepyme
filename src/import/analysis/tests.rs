//! Qué ve y qué puede cambiar cada persona al importar: al comprobar el archivo y al guardarlo.
use super::clients::HIDDEN;
use super::*;
use crate::import::apply;
use perms::{A, Cells, Field, Grant, M};
use team::{Principal, USER};

mod azar;
mod casos;
mod orden;

const TODO: [M; 5] = [
    M::Leads,
    M::Contactos,
    M::Oportunidades,
    M::Proyectos,
    M::Facturacion,
];
/// El NIF de la ficha 1, el de la 2 y uno que no tiene nadie.
const NIF: [&str; 3] = ["10000001S", "10000002Q", "10000009T"];
/// Persona con estos permisos sobre los módulos de `TODO`, además de poder importar.
fn persona(login: &str, celdas: &[(A, u8)], ocultos: &[Field]) -> Principal {
    let mut cells = Cells::default();
    for a in [A::Ver, A::Importar] {
        cells.set(M::Datos, a, perms::ALL)
    }
    for m in TODO {
        for (a, scope) in celdas {
            cells.set(m, *a, *scope)
        }
    }
    Principal::User(Arc::new(Grant {
        login: login.into(),
        cells: cells.normalized(),
        hidden: ocultos.iter().fold(0, |acc, f| acc | f.bit()),
        ..Default::default()
    }))
}
/// Luis, con justo estos permisos además de poder importar.
fn luis(celdas: &[(M, &[A], u8)]) -> Principal {
    let mut cells = Cells::default();
    for a in [A::Ver, A::Importar] {
        cells.set(M::Datos, a, perms::ALL)
    }
    for (m, acts, scope) in celdas {
        for a in *acts {
            cells.set(*m, *a, *scope)
        }
    }
    Principal::User(Arc::new(Grant {
        login: "luis".into(),
        cells: cells.normalized(),
        ..Default::default()
    }))
}
/// Importa solo lo suyo y solo ve lo suyo.
fn comercial() -> Principal {
    let suyo = perms::OWN;
    persona(
        "luis",
        &[(A::Ver, suyo), (A::Importar, suyo), (A::Importes, suyo)],
        &[],
    )
}
/// Todos los permisos, con estos campos ocultos.
fn sin_ver(ocultos: &[Field]) -> Principal {
    let todo = perms::ALL;
    persona(
        "eva",
        &[(A::Ver, todo), (A::Importar, todo), (A::Importes, todo)],
        ocultos,
    )
}
fn ficha(id: u64, name: &str, assigned: &str) -> Contact {
    Contact {
        id,
        name: name.into(),
        email: format!("ficha{id}@example.org"),
        phone: format!("+34 600 000 00{id}"),
        assigned: assigned.into(),
        stage: Stage::Client,
        profile: crate::contacts::Profile {
            tax: NIF[id as usize - 1].into(),
            address: format!("Calle {id}"),
            notes: format!("Nota de {id}"),
            ext: format!("E-{id}"),
            ..Default::default()
        },
        deals: vec![Deal {
            id: 1,
            name: "Web".into(),
            amount: 90_000,
            ext: format!("O-{id}"),
            ..Default::default()
        }],
        ..Default::default()
    }
}
/// La misma ficha, cuando aún es un lead.
fn lead(id: u64, name: &str, assigned: &str) -> Contact {
    Contact {
        stage: Stage::Lead,
        ..ficha(id, name, assigned)
    }
}
fn sin_ventas(c: Contact) -> Contact {
    Contact { deals: vec![], ..c }
}
/// Dos fichas: la 1 es de Luis y la 2, de Rosa.
fn dos() -> [Contact; 2] {
    [ficha(1, "Propia", "luis"), ficha(2, "Secreta", "rosa")]
}

/// Un CRM en memoria y la carpeta con un archivo que importar.
struct Caso {
    db: Database,
    input: Input,
}
impl Caso {
    /// `filas` lleva delante los campos a los que va cada columna.
    fn new(kind: Kind, contactos: &[Contact], filas: &[&[&'static str]]) -> Self {
        let db = Database::builder()
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .unwrap();
        let tx = db.begin_write().unwrap();
        {
            let mut t = tx.open_table(TABLE).unwrap();
            for c in contactos {
                t.insert(c.id, records::json(c).unwrap().as_str()).unwrap();
            }
            tx.open_table(sales::PRODUCTS).unwrap();
            tx.open_table(dashboard::SETTINGS).unwrap();
        }
        tx.commit().unwrap();
        let mut buf = [0; 8];
        getrandom::getrandom(&mut buf).unwrap();
        let dir = std::env::temp_dir().join(format!("pul-analisis-{:x}", u64::from_be_bytes(buf)));
        std::fs::create_dir_all(&dir).unwrap();
        let rows: String = filas
            .iter()
            .map(|f| {
                let celdas: Vec<String> = f.iter().map(|v| CellKind::Text.cell(v)).collect();
                records::json(&celdas).unwrap() + "\n"
            })
            .collect();
        std::fs::write(dir.join("rows.jsonl"), rows).unwrap();
        let input = Input {
            kind,
            rows: dir.join("rows.jsonl"),
            review: dir.join("revision.jsonl"),
            plan: dir.join("plan.jsonl"),
            header_row: 0,
            sheet: String::new(),
            mapping: filas[0].iter().map(|k| Some(*k)).collect(),
            numbers: Numbers::Auto,
            dates: Dates::Auto,
            parts: HashSet::new(),
            fixes: HashMap::new(),
            excluded: HashSet::new(),
            decisions: HashMap::new(),
            policy: Policy::default(),
            owner: String::new(),
            mine: String::new(),
            users: None,
        };
        Caso { db, input }
    }
    /// Quien comprueba puede asignar registros a estas cuentas.
    fn cuentas(mut self, users: &[&str]) -> Self {
        self.input.users = Some(users.iter().map(|u| (*u).to_owned()).collect());
        self
    }
    /// Con los duplicados se hace esto y se actualizan estos campos.
    fn con(mut self, dup: Action, update: &[&str]) -> Self {
        self.input.policy.dup = dup;
        self.input.policy.update = update.iter().map(|u| (*u).to_owned()).collect();
        self
    }
    fn comprobar(&self, who: &Principal) -> (Analysis, Vec<Review>) {
        USER.sync_scope(who.clone(), || {
            let a = run(&self.db, &self.input, &AtomicUsize::new(0)).unwrap();
            (a, page(&self.input.review, Group::All, 0, 100).unwrap().0)
        })
    }
    fn plan(&self) -> Vec<Op> {
        let raw = std::fs::read_to_string(&self.input.plan).unwrap();
        raw.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
    fn guardar(&self, who: &Principal, a: &Analysis) -> Res<u64> {
        USER.sync_scope(who.clone(), || {
            apply::commit(
                &self.db,
                apply::Request {
                    kind: self.input.kind,
                    plan: &self.input.plan,
                    review: &self.input.review,
                    stamp: &a.stamp,
                    file: "a.csv",
                    digest: "",
                    counts: &a.counts,
                    who: "x",
                    spent: 0,
                },
            )
        })
    }
    fn fichas(&self) -> Vec<Contact> {
        // El hueco de una que se quitó no es una ficha.
        let all: Vec<Contact> = records::list(&self.db, TABLE).unwrap();
        all.into_iter().filter(|c| !c.erased).collect()
    }
    fn diario(&self, lote: u64) -> records::Journal {
        let diario = records::one(&self.db, records::JOURNALS, lote);
        diario.unwrap().unwrap()
    }
    fn ajustes(&self) -> dashboard::Settings {
        let tx = self.db.begin_read().unwrap();
        let t = tx.open_table(dashboard::SETTINGS).unwrap();
        let guardados = t.get(0).unwrap();
        guardados.map_or_else(Default::default, |v| {
            serde_json::from_str(v.value()).unwrap()
        })
    }
    /// Guarda unos ajustes con estos cambios sobre los iniciales.
    fn ajusta(&self, f: impl FnOnce(&mut serde_json::Value)) {
        let mut s = serde_json::to_value(dashboard::Settings::default()).unwrap();
        f(&mut s);
        let tx = self.db.begin_write().unwrap();
        tx.open_table(dashboard::SETTINGS)
            .unwrap()
            .insert(0, s.to_string().as_str())
            .unwrap();
        tx.commit().unwrap();
    }
    /// Cambia un registro por detrás, o lo crea a partir de `base` si no existe.
    fn toca<T: Serialize>(
        &self,
        tabla: TableDefinition<u64, &str>,
        id: u64,
        base: &T,
        f: impl FnOnce(&mut serde_json::Value),
    ) {
        let guardado: Option<serde_json::Value> = records::one(&self.db, tabla, id).unwrap();
        let mut item = guardado.unwrap_or_else(|| serde_json::to_value(base).unwrap());
        f(&mut item);
        let tx = self.db.begin_write().unwrap();
        tx.open_table(tabla)
            .unwrap()
            .insert(id, item.to_string().as_str())
            .unwrap();
        tx.commit().unwrap();
    }
}
impl Drop for Caso {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.input.rows.parent().unwrap());
    }
}
fn avisos(r: &Review) -> Vec<&str> {
    r.issues.iter().map(|i| i.m.as_str()).collect()
}
/// La fila se omite sin nada que elegir y sin decir con qué coincide.
fn omitida(r: &Review, why: &str) {
    assert_eq!(r.s, Outcome::Duplicate, "fila {}", r.n);
    assert!(r.dup.is_none() && r.act == Action::Skip && r.can == [Action::Skip]);
    assert_eq!(avisos(r), [why]);
}

#[test]
fn una_ficha_ajena_solo_se_puede_omitir() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "nif", "id_externo", "id_crm"],
        &["Fila", "ficha2@example.org", "", "", ""],
        &["Fila", "", "", "E-2", ""],
        &["Fila", "", "", "", "2"],
        // Coincide a la vez con la suya y con la ajena.
        &["Fila", "ficha2@example.org", "", "E-1", ""],
        &["Propia Gil", "ficha1@example.org", "", "", ""],
    ];
    let mut caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["name"]);
    // Lo que llegue del formulario no abre ninguna otra puerta.
    for (n, a) in [
        (2, Action::Update),
        (3, Action::Create),
        (4, Action::Fill),
        (5, Action::Review),
    ] {
        caso.input.decisions.insert(n, a);
    }
    let (a, rows) = caso.comprobar(&comercial());
    for r in &rows[..4] {
        omitida(r, HIDDEN)
    }
    assert_eq!((a.counts.dup, a.counts.update, a.counts.new), (4, 1, 0));
    let vista = std::fs::read_to_string(&caso.input.review).unwrap();
    assert!(!vista.contains("Secreta") && vista.contains("Propia"));
    assert!(matches!(caso.plan()[..], [Op::PatchContact { id: 1, .. }]));
    // El lote guarda la fila omitida, pero no con qué ficha coincidía.
    let lote = caso.guardar(&comercial(), &a).unwrap();
    let diario = caso.diario(lote);
    assert_eq!(diario.rows.len(), 4);
    assert!(!records::json(&diario).unwrap().contains("Secreta"));
    let nombres: Vec<String> = caso.fichas().into_iter().map(|c| c.name).collect();
    assert_eq!(nombres, ["Propia Gil", "Secreta"]);
    // A la propietaria no le cambia nada.
    caso.input.excluded = [3, 4, 5, 6].into();
    let (_, rows) = caso.comprobar(&Principal::owner("ana"));
    assert_eq!(rows[0].dup.as_ref().unwrap().label, "Secreta");
    assert!(rows[0].can.contains(&Action::Update) && rows[0].issues.is_empty());
}
#[test]
fn parecerse_a_una_ficha_ajena_no_se_dice() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "telefono"],
        &["Otro", "600000002"],
        &["Secreta", ""],
        &["Otro más", "600000001"],
    ];
    let caso = Caso::new(Kind::Clients, &dos(), filas);
    let (_, rows) = caso.comprobar(&comercial());
    for r in &rows[..2] {
        assert!(r.s == Outcome::New && r.dup.is_none() && r.issues.is_empty());
    }
    assert_eq!(rows[2].dup.as_ref().unwrap().label, "Propia");
    // A quien la ve, un teléfono le hace decidir. El nombre, si la fila no trae nada más, basta.
    let (_, rows) = caso.comprobar(&Principal::owner("ana"));
    let estados: Vec<Outcome> = rows.iter().map(|r| r.s).collect();
    let duda = Outcome::Undecided;
    assert_eq!(estados, [duda, Outcome::Duplicate, duda]);
    assert_eq!(rows[1].dup.as_ref().unwrap().by, "el nombre");
}
#[test]
fn una_ficha_que_se_ve_y_no_se_puede_cambiar_no_se_compara() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "telefono", "nif"],
        &["Propia", "ficha1@example.org", "", ""],
        &["Fila", "", "600000001", ""],
        // Marketing no ve los NIF: ni siquiera puede saber que es de esa ficha.
        &["Fila", "", "", NIF[0]],
    ];
    let caso = Caso::new(Kind::Clients, &dos(), filas);
    let (_, rows) = caso.comprobar(&Principal::role("marta", "marketing"));
    omitida(
        &rows[0],
        "Ya tiene ficha en el CRM y tu perfil no puede cambiarla al importar.",
    );
    assert_eq!(rows[1].s, Outcome::Undecided);
    assert_eq!(rows[1].can, [Action::Create, Action::Skip]);
    let dup = rows[1].dup.as_ref().unwrap();
    assert!(dup.label == "otra ficha del CRM" && dup.id.is_empty() && dup.diffs.is_empty());
    omitida(&rows[2], HIDDEN);
}
#[test]
fn un_nif_que_no_se_ve_no_dice_de_quien_es() {
    // El NIF es el de la misma ficha, el de otra o el de nadie: la respuesta tiene que ser igual.
    let respuestas: Vec<String> = NIF
        .into_iter()
        .map(|nif| {
            let filas: &[&[&'static str]] = &[
                &["nombre", "email", "nif"],
                &["propia gil", "ficha1@example.org", nif],
            ];
            let caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["tax"]);
            let mut row = caso.comprobar(&sin_ver(&[Field::Fiscal])).1.remove(0);
            row.vals.clear();
            assert!(caso.plan().is_empty());
            records::json(&row).unwrap()
        })
        .collect();
    assert!(respuestas[0].contains("Propia"));
    assert!(respuestas.iter().all(|r| *r == respuestas[0]));
    // Citado en un proyecto junto al nombre de otra ficha, tampoco lo mueve de ella. Se avisa de que no
    // se ha usado, y con las mismas palabras sea de quien sea.
    let mut avisos = vec![];
    for nif in NIF {
        let filas: &[&[&'static str]] = &[
            &["proyecto", "cliente", "cliente_nif"],
            &["Obra", "Propia", nif],
            &["Otra", "", nif],
        ];
        let caso = Caso::new(Kind::Projects, &dos(), filas);
        let (_, rows) = caso.comprobar(&sin_ver(&[Field::Fiscal]));
        assert!(rows[0].s == Outcome::New && rows[1].s == Outcome::Failed);
        assert_eq!(rows[0].issues.len(), 1);
        avisos.push(records::json(&rows[0].issues).unwrap());
        let plan = caso.plan();
        let [Op::Project { client, .. }] = &plan[..] else {
            panic!("un solo proyecto")
        };
        assert_eq!(*client, Target::Id(1));
    }
    assert!(avisos[0].contains("tu perfil no ve los NIF"));
    assert!(avisos.iter().all(|a| *a == avisos[0]));
}
#[test]
fn los_campos_ocultos_ni_se_comparan_ni_se_escriben() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "direccion", "observaciones"],
        &["Propia Gil", "ficha1@example.org", "Otra", "Mías"],
        &["Nueva", "", "Suya", "Mías"],
    ];
    let todo = ["name", "address", "city", "notes"];
    for act in [Action::Update, Action::Fill] {
        for vacia in [false, true] {
            let mut c = ficha(1, "Propia", "");
            if vacia {
                c.profile = Default::default();
            }
            let caso = Caso::new(Kind::Clients, &[c], filas).con(act, &todo);
            let quien = sin_ver(&[Field::Fiscal, Field::Notas]);
            let (a, rows) = caso.comprobar(&quien);
            let dup = rows[0].dup.as_ref().unwrap();
            assert_eq!(dup.diffs.len(), 1, "solo el nombre");
            // El aviso es el mismo tanto si la ficha tenía esos datos como si no.
            assert_eq!(
                avisos(&rows[0])[0],
                "Tu perfil no ve estos datos y se conserva lo que haya en el CRM: Dirección, Observaciones."
            );
            caso.guardar(&quien, &a).unwrap();
            let fichas = caso.fichas();
            let direccion = if vacia { "" } else { "Calle 1" };
            assert_eq!(fichas[0].profile.address, direccion);
            // En una ficha nueva sí se guarda lo que trae el archivo.
            assert_eq!(fichas[1].profile.address, "Suya");
            assert_eq!(fichas[1].profile.notes, "Mías");
        }
    }
}
#[test]
fn una_oportunidad_solo_cuelga_de_una_ficha_que_se_alcanza() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "cliente_email", "id_externo"],
        &["Nueva", "", "ficha2@example.org", ""],
        &["Nueva", "Secreta", "", ""],
        &["Nueva", "Nadie", "", ""],
        // Con el identificador de la ajena, pero de un cliente suyo: es otra, y entra sin él.
        &["Nueva", "Propia", "", "O-2"],
        &["Web", "Propia", "", ""],
        &["Nueva", "Propia", "", ""],
    ];
    let mut caso = Caso::new(Kind::Deals, &dos(), filas);
    let (a, rows) = caso.comprobar(&comercial());
    assert_eq!(
        avisos(&rows[0]),
        ["Cliente: no se puede usar «ficha2@example.org». Consulta con tu responsable."]
    );
    // Por el nombre, igual que si no existiera.
    assert_eq!(
        avisos(&rows[1])[0].replace("Secreta", "Nadie"),
        avisos(&rows[2])[0]
    );
    let neutro = "El identificador externo de esta fila no se puede usar y no se guardará.";
    assert_eq!((rows[3].s, avisos(&rows[3])), (Outcome::New, vec![neutro]));
    assert!(rows[3].dup.is_none());
    assert_eq!(rows[4].dup.as_ref().unwrap().label, "Web · Propia");
    assert_eq!(rows[5].dup.as_ref().unwrap().row, 5);
    assert_eq!((a.counts.new, a.counts.errors, a.counts.dup), (1, 3, 2));
    assert_eq!(a.counts.missing_clients, 2);
    // Si cada registro tiene el suyo, es de la ajena.
    caso.input.policy.own_ids = true;
    omitida(&caso.comprobar(&comercial()).1[3], HIDDEN);
    caso.input.policy.own_ids = false;
    // Crear las fichas que faltan no duplica el correo de la ajena.
    caso.input.policy.create_clients = true;
    let (a, rows) = caso.comprobar(&comercial());
    assert_eq!(rows[0].s, Outcome::Failed);
    caso.guardar(&comercial(), &a).unwrap();
    let fichas = caso.fichas();
    assert_eq!(fichas[1].deals.len(), 1, "la ajena sigue igual");
    let nombres: Vec<&str> = fichas.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(nombres, ["Propia", "Secreta", "Secreta", "Nadie"]);
}
#[test]
fn el_importe_de_una_oportunidad_ajena_ni_se_compara_ni_se_escribe() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "importe", "probabilidad", "id_externo"],
        &["Web", "Propia", "1000", "60", "O-1"],
        &["Web", "Secreta", "1000", "70", "O-2"],
    ];
    let caso = Caso::new(Kind::Deals, &dos(), filas).con(Action::Update, &["amount", "prob"]);
    let todo = perms::ALL;
    // Las ve y las importa todas, y solo ve los importes de las suyas.
    let luis = persona(
        "luis",
        &[
            (A::Ver, todo),
            (A::Importar, todo),
            (A::Importes, perms::OWN),
        ],
        &[],
    );
    let (a, rows) = caso.comprobar(&luis);
    let compara = |r: &Review| -> Vec<String> {
        let diffs = &r.dup.as_ref().unwrap().diffs;
        let cambia = diffs.iter().filter(|d| d.3);
        cambia.map(|d| format!("{} → {}", d.0, d.1)).collect()
    };
    assert_eq!(
        compara(&rows[0]),
        ["Importe estimado → 900,00 €", "Probabilidad % → "]
    );
    assert_eq!(compara(&rows[1]), ["Probabilidad % → "]);
    assert!(avisos(&rows[0]).is_empty());
    assert_eq!(
        avisos(&rows[1]),
        ["Tu perfil no ve estos datos y se conserva lo que haya en el CRM: Importe estimado."]
    );
    // Lo que se comprobó viéndolos todos ya no se guarda si ahora no llegan a esa ficha.
    let (entero, _) = caso.comprobar(&Principal::owner("ana"));
    assert_eq!(caso.guardar(&luis, &entero).unwrap_err(), apply::STALE);
    caso.comprobar(&luis);
    caso.guardar(&luis, &a).unwrap();
    let ventas: Vec<_> = caso.fichas().into_iter().flat_map(|c| c.deals).collect();
    let quedan: Vec<_> = ventas.iter().map(|d| (d.amount, d.prob)).collect();
    assert_eq!(quedan, [(100_000, 60), (90_000, 70)]);
}
#[test]
fn entre_varios_clientes_iguales_solo_cuentan_los_que_se_alcanzan() {
    let filas: &[&[&'static str]] = &[&["nombre", "cliente"], &["Nueva", "Repetida"]];
    let fichas = [ficha(1, "Repetida", "luis"), ficha(2, "Repetida", "rosa")];
    let caso = Caso::new(Kind::Deals, &fichas, filas);
    caso.comprobar(&comercial());
    assert!(matches!(
        caso.plan()[..],
        [Op::Deal {
            client: Target::Id(1),
            ..
        }]
    ));
    let (_, rows) = caso.comprobar(&Principal::owner("ana"));
    assert!(avisos(&rows[0])[0].contains("hay 2 fichas"));
}
#[test]
fn al_guardar_se_miran_otra_vez_los_permisos() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "observaciones"],
        &["Secreta Gil", "ficha2@example.org", "Cambiadas"],
    ];
    let caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["name", "notes"]);
    let antes = records::json(&caso.fichas()).unwrap();
    let (a, _) = caso.comprobar(&Principal::owner("ana"));
    // Lo comprobó cuando podía: ahora no llega a la ficha, no ve las notas o ya no importa.
    let sin_permiso = persona("luis", &[(A::Ver, perms::ALL)], &[]);
    for (quien, error) in [
        (comercial(), apply::STALE),
        (sin_ver(&[Field::Notas]), apply::STALE),
        (
            sin_permiso,
            "Ya no tienes permiso para importar estos datos.",
        ),
    ] {
        assert_eq!(caso.guardar(&quien, &a).unwrap_err(), error);
        assert_eq!(records::json(&caso.fichas()).unwrap(), antes);
    }
    caso.guardar(&Principal::owner("ana"), &a).unwrap();
    assert_eq!(caso.fichas()[1].profile.notes, "Cambiadas");
    // Lo mismo con el cliente del que cuelga una oportunidad, un proyecto o una factura.
    for (kind, filas) in [
        (
            Kind::Deals,
            [["nombre", "cliente"], ["Nueva", "Secreta"]].map(Vec::from),
        ),
        (
            Kind::Projects,
            [["proyecto", "cliente"], ["Nuevo", "Secreta"]].map(Vec::from),
        ),
    ] {
        let filas: Vec<&[&'static str]> = filas.iter().map(Vec::as_slice).collect();
        let caso = Caso::new(kind, &dos(), &filas);
        let (a, _) = caso.comprobar(&Principal::owner("ana"));
        assert_eq!(a.counts.new, 1);
        assert_eq!(caso.guardar(&comercial(), &a).unwrap_err(), apply::STALE);
        caso.guardar(&Principal::owner("ana"), &a).unwrap();
    }
}
#[test]
fn el_propio_lote_no_se_quita_el_permiso() {
    // Solo ve leads: con la primera oportunidad, la ficha deja de serlo.
    let quien = luis(&[
        (M::Leads, &[A::Ver, A::Asignar], perms::ALL),
        (M::Oportunidades, &[A::Ver, A::Importar], perms::ALL),
    ]);
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "responsable"],
        &["Primera", "Lead", "rosa"],
        &["Segunda", "Lead", "rosa"],
    ];
    let caso = Caso::new(Kind::Deals, &[lead(1, "Lead", "rosa")], filas).cuentas(&["rosa"]);
    let (a, _) = caso.comprobar(&quien);
    caso.guardar(&quien, &a).unwrap();
    let c = caso.fichas().remove(0);
    assert_eq!((c.deals.len(), c.stage), (3, Stage::Deal));
    assert!(c.deals[1..].iter().all(|d| d.owner == "rosa"));
}
#[test]
fn ganar_una_oportunidad_solo_hace_cliente_a_quien_se_puede_cambiar_de_fase() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "estado"],
        &["Web", "Ficha", "Ganada"],
    ];
    let importa: (M, &[A], u8) = (M::Oportunidades, &[A::Ver, A::Importar], perms::ALL);
    let ve = |mas: &'static [A]| luis(&[(M::Leads, mas, 5), (M::Contactos, &[A::Ver], 5), importa]);
    let (sin, con) = (ve(&[A::Ver]), ve(&[A::Ver, A::Editar]));
    let no_pasa = "La oportunidad entra como ganada, pero la ficha no pasa a Cliente: tu perfil no puede hacer ese cambio.";
    for (quien, fase, aviso) in [
        (&sin, Stage::Lead, vec![no_pasa]),
        (&con, Stage::Client, vec![]),
    ] {
        let caso = Caso::new(Kind::Deals, &[sin_ventas(lead(1, "Ficha", ""))], filas);
        let (a, rows) = caso.comprobar(quien);
        assert_eq!((rows[0].s, avisos(&rows[0])), (Outcome::New, aviso));
        caso.guardar(quien, &a).unwrap();
        let c = caso.fichas().remove(0);
        assert_eq!((c.deals.len(), c.stage), (1, fase));
    }
    // No se avisa de lo que no iba a pasar: ya es cliente, o se ha elegido no tocar la fase.
    let cliente = Caso::new(Kind::Deals, &[sin_ventas(ficha(1, "Ficha", ""))], filas);
    assert!(cliente.comprobar(&sin).1[0].issues.is_empty());
    let mut caso = Caso::new(Kind::Deals, &[sin_ventas(lead(1, "Ficha", ""))], filas);
    let (a, _) = caso.comprobar(&con);
    assert_eq!(caso.guardar(&sin, &a).unwrap_err(), apply::STALE);
    caso.input.policy.move_stage = false;
    assert!(caso.comprobar(&sin).1[0].issues.is_empty());
}
/// Lo que se avisa del responsable que trae el archivo a quien no puede asignar.
const NO_ASIGNA: &str =
    "Responsable: tu perfil no puede asignar este registro a otra persona y este dato no se usa.";
#[test]
fn el_responsable_del_archivo_solo_vale_para_quien_puede_asignar() {
    let ana = Principal::owner("ana");
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "responsable"],
        &["Una", "", "rosa"],
        &["Otra", "", "nadie-asi"],
        &["Propia", "ficha1@example.org", "rosa"],
        &["Secreta", "ficha2@example.org", ""],
    ];
    let campos = ["name", "assigned"];
    let nuevo = |fichas: &[Contact]| {
        let mut caso = Caso::new(Kind::Clients, fichas, filas).con(Action::Update, &campos);
        caso.input.policy.clear = true;
        caso
    };
    let responsables =
        |caso: &Caso| -> Vec<String> { caso.fichas().into_iter().map(|c| c.assigned).collect() };
    // Importa toda la empresa y no asigna: contesta lo mismo exista o no la cuenta, y nada cambia de manos.
    let quien = sin_ver(&[]);
    let caso = nuevo(&dos());
    let (a, rows) = caso.comprobar(&quien);
    assert_eq!(
        (avisos(&rows[0]), avisos(&rows[1])),
        (vec![NO_ASIGNA], vec![NO_ASIGNA])
    );
    assert_eq!(
        (rows[0].s, rows[0].lost.clone()),
        (Outcome::New, vec!["Responsable: rosa".to_owned()])
    );
    let se_conserva =
        "Tu perfil no puede cambiar estos datos y se conserva lo que haya en el CRM: Responsable.";
    for r in &rows[2..] {
        assert!(
            avisos(r).contains(&se_conserva),
            "fila {}: {:?}",
            r.n,
            avisos(r)
        );
        assert!(
            r.dup
                .iter()
                .flat_map(|d| &d.diffs)
                .all(|d| d.0 != "Responsable" || !d.3)
        );
    }
    caso.guardar(&quien, &a).unwrap();
    assert_eq!(responsables(&caso), ["luis", "rosa", "", ""]);
    // En las observaciones, que lee más gente, no se anota.
    assert!(
        caso.fichas()
            .iter()
            .all(|c| !c.profile.notes.contains("Responsable"))
    );
    // La propietaria sí reparte. Lo que comprobó ella no lo guarda quien no puede.
    let caso = nuevo(&dos()).cuentas(&["rosa", "luis"]);
    let (a, rows) = caso.comprobar(&ana);
    assert!(avisos(&rows[1])[0].ends_with("Cuentas disponibles: rosa, luis."));
    assert_eq!(caso.guardar(&quien, &a).unwrap_err(), apply::STALE);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(responsables(&caso), ["rosa", "", "rosa"]);
    // Cambiar solo el responsable de una ficha, sin crear nada, tampoco.
    let caso = Caso::new(Kind::Clients, &dos(), &[filas[0], filas[3]])
        .con(Action::Update, &["assigned"])
        .cuentas(&["rosa"]);
    let (a, _) = caso.comprobar(&ana);
    assert_eq!(caso.guardar(&quien, &a).unwrap_err(), apply::STALE);
}
#[test]
fn se_asigna_segun_el_modulo_de_cada_ficha() {
    // Asigna leads, pero no lo de Contactos.
    let quien = luis(&[
        (M::Leads, &[A::Ver, A::Importar, A::Asignar], perms::OWN),
        (M::Contactos, &[A::Ver, A::Importar], perms::OWN),
        (M::Oportunidades, &[A::Ver, A::Importar], perms::OWN),
    ]);
    let filas: &[&[&'static str]] = &[
        &["nombre", "estado", "responsable"],
        &["Uno", "", "rosa"],
        &["Dos", "Cliente", "rosa"],
        &["Tres", "Cliente", "yo"],
    ];
    let mut caso = Caso::new(Kind::Clients, &[], filas).cuentas(&["rosa"]);
    caso.input.mine = "luis".into();
    let (a, rows) = caso.comprobar(&quien);
    assert!(avisos(&rows[0]).is_empty() && avisos(&rows[2]).is_empty());
    assert_eq!(avisos(&rows[1]), [NO_ASIGNA]);
    caso.guardar(&quien, &a).unwrap();
    let quedan: Vec<String> = caso.fichas().into_iter().map(|c| c.assigned).collect();
    assert_eq!(quedan, ["rosa", "luis", "luis"]);
    // El responsable de una oportunidad pide lo mismo que el de su ficha, también al cambiarlo.
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "responsable"],
        &["Nueva", "De lead", "rosa"],
        &["Nueva", "De cliente", "rosa"],
        &["Web", "De lead", "rosa"],
        &["Web", "De cliente", "rosa"],
    ];
    let fichas = [lead(1, "De lead", "luis"), ficha(2, "De cliente", "luis")];
    let caso = Caso::new(Kind::Deals, &fichas, filas)
        .con(Action::Update, &["owner"])
        .cuentas(&["rosa"]);
    let (a, rows) = caso.comprobar(&quien);
    let sin_usar = rows.iter().map(|r| avisos(r).contains(&NO_ASIGNA));
    assert!(sin_usar.eq([false, true, false, true]));
    caso.guardar(&quien, &a).unwrap();
    let quien_lleva = |c: &Contact| c.deals.iter().map(|d| d.owner.clone()).collect();
    let quedan: Vec<Vec<String>> = caso.fichas().iter().map(quien_lleva).collect();
    assert_eq!(quedan, [["rosa", "rosa"], ["", ""]]);
    // Lo comprobado por la propietaria, tampoco lo guarda.
    for fila in [2, 4] {
        let caso = Caso::new(Kind::Deals, &fichas, &[filas[0], filas[fila]])
            .con(Action::Update, &["owner"])
            .cuentas(&["rosa"]);
        let (a, _) = caso.comprobar(&Principal::owner("ana"));
        assert_eq!(caso.guardar(&quien, &a).unwrap_err(), apply::STALE);
    }
}
#[test]
fn el_responsable_de_un_proyecto_pide_asignar() {
    let filas: &[&[&'static str]] = &[&["proyecto", "responsable"], &["Obra", "rosa"]];
    let caso = Caso::new(Kind::Projects, &[], filas);
    let (a, rows) = caso.comprobar(&sin_ver(&[]));
    assert_eq!((a.counts.new, avisos(&rows[0])), (1, vec![NO_ASIGNA]));
    assert!(matches!(&caso.plan()[..], [Op::Project { sheet, .. }] if sheet.assigned.is_empty()));
    let caso = Caso::new(Kind::Projects, &[], filas).cuentas(&["rosa"]);
    let (a, _) = caso.comprobar(&Principal::owner("ana"));
    let con = luis(&[(M::Proyectos, &[A::Ver, A::Importar, A::Asignar], perms::OWN)]);
    assert_eq!(caso.guardar(&sin_ver(&[]), &a).unwrap_err(), apply::STALE);
    caso.guardar(&con, &a).unwrap();
}
#[test]
fn cada_fase_se_crea_con_el_permiso_de_su_modulo() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "estado"],
        &["Uno", "Lead"],
        &["Dos", ""],
        &["Tres", "Cliente"],
        &["Cuatro", "Oportunidad"],
        &["Cinco", "Archivado"],
    ];
    let estados = |rows: &[Review]| rows.iter().map(|r| r.s.to_string()).collect::<String>();
    // Marketing solo importa leads.
    let marta = Principal::role("marta", "marketing");
    let mut caso = Caso::new(Kind::Clients, &[], filas);
    let (_, rows) = caso.comprobar(&marta);
    assert_eq!(estados(&rows), "NNEEE");
    assert!(avisos(&rows[2])[0].contains("solo puede crear leads"));
    caso.input.fixes = [3, 4, 5]
        .map(|n| ((n + 1, "estado".into()), "Lead".into()))
        .into();
    let (a, rows) = caso.comprobar(&marta);
    assert_eq!(estados(&rows), "NNNNN");
    caso.guardar(&marta, &a).unwrap();
    assert!(caso.fichas().iter().all(|c| c.stage == Stage::Lead));
    let caso = Caso::new(Kind::Clients, &[], filas);
    let (a, rows) = caso.comprobar(&Principal::owner("ana"));
    assert_eq!(estados(&rows), "NNNNN");
    assert_eq!(caso.guardar(&marta, &a).unwrap_err(), apply::STALE);
    // Y al revés: solo Contactos. La fase se puede escribir aunque el archivo no traiga esa columna.
    let ve: (M, &[A], u8) = (M::Contactos, &[A::Ver, A::Importar], perms::ALL);
    let quien = luis(&[ve]);
    let mut caso = Caso::new(Kind::Clients, &[], &[&["nombre"], &["Uno"]]);
    let (_, rows) = caso.comprobar(&quien);
    assert!(rows[0].s == Outcome::Failed && avisos(&rows[0])[0].contains("no puede crear leads"));
    caso.input
        .fixes
        .insert((2, "estado".into()), "Cliente".into());
    let (a, _) = caso.comprobar(&quien);
    caso.guardar(&quien, &a).unwrap();
    assert_eq!(caso.fichas()[0].stage, Stage::Client);
    // Quien da de alta leads a mano también puede importarlos.
    let caso = Caso::new(Kind::Clients, &[], &[&["nombre"], &["Uno"]]);
    let da_altas = luis(&[ve, (M::Leads, &[A::Ver, A::Crear], perms::OWN)]);
    assert_eq!(caso.comprobar(&da_altas).0.counts.new, 1);
}
#[test]
fn las_fichas_que_faltan_las_crea_quien_importa_contactos() {
    let ana = Principal::owner("ana");
    let factura: &[&[&'static str]] = &[
        &["numero", "cliente", "emision", "total"],
        &["H-7", "Fantasma", "2030-01-10", "10"],
    ];
    let obra: &[&[&'static str]] = &[&["proyecto", "cliente"], &["Nuevo", "Fantasma"]];
    for (kind, filas, rol, estado) in [
        (Kind::Invoices, factura, "facturacion", Outcome::New),
        (
            Kind::Projects,
            obra,
            "responsable-proyectos",
            Outcome::Failed,
        ),
    ] {
        let mut caso = Caso::new(kind, &[], filas);
        caso.input.policy.create_clients = true;
        let quien = Principal::role("eva", rol);
        let (a, rows) = caso.comprobar(&quien);
        assert_eq!((rows[0].s, a.counts.clients_new), (estado, 0), "{rol}");
        assert!(!avisos(&rows[0])[0].contains("Crear las fichas"));
        assert!(
            caso.plan()
                .iter()
                .all(|op| !matches!(op, Op::Contact { .. }))
        );
        let (a, _) = caso.comprobar(&ana);
        assert_eq!(a.counts.clients_new, 1);
        assert_eq!(caso.guardar(&quien, &a).unwrap_err(), apply::STALE);
        caso.guardar(&ana, &a).unwrap();
        assert_eq!(caso.fichas()[0].stage, Stage::Client);
    }
}
#[test]
fn la_fase_de_una_ficha_se_cambia_como_a_mano() {
    let ana = Principal::owner("ana");
    let marta = Principal::role("marta", "marketing");
    let importa: &[A] = &[A::Ver, A::Importar];
    let contactos = luis(&[
        (M::Contactos, importa, perms::ALL),
        (M::Leads, importa, perms::ALL),
    ]);
    let recupera = luis(&[(
        M::Contactos,
        &[A::Ver, A::Importar, A::Restaurar],
        perms::ALL,
    )]);
    // Fase que tiene, la que trae el archivo, quién la importa y si puede.
    for (de, a, quien, puede) in [
        (Stage::Lead, Stage::Archived, &marta, false),
        (Stage::Lead, Stage::Deal, &marta, true),
        (Stage::Lead, Stage::Deal, &contactos, false),
        (Stage::Archived, Stage::Client, &contactos, false),
        (Stage::Archived, Stage::Client, &recupera, true),
        (Stage::Client, Stage::Archived, &ana, true),
    ] {
        let fila = ["ficha1@example.org", "Propia", a.text()];
        let filas: &[&[&'static str]] = &[&["email", "nombre", "estado"], &fila];
        let c = Contact {
            stage: de,
            ..ficha(1, "Propia", "")
        };
        let caso = Caso::new(Kind::Clients, &[c], filas).con(Action::Update, &["stage"]);
        let (r, rows) = caso.comprobar(quien);
        assert_eq!(r.counts.update, usize::from(puede), "{de} → {a}");
        if puede {
            caso.guardar(quien, &r).unwrap();
        } else {
            assert_eq!(
                avisos(&rows[0]),
                [
                    "Tu perfil no puede cambiar estos datos y se conserva lo que haya en el CRM: Estado comercial.",
                    "No hay nada más que cambiar."
                ]
            );
            let (r, _) = caso.comprobar(&ana);
            assert_eq!(caso.guardar(quien, &r).unwrap_err(), apply::STALE);
        }
        assert_eq!(caso.fichas()[0].stage, if puede { a } else { de });
    }
}
#[test]
fn deshacer_no_toca_lo_que_ya_no_se_alcanza() {
    let ana = Principal::owner("ana");
    let deshace = |caso: &Caso, quien: &Principal, lote| {
        USER.sync_scope(quien.clone(), || {
            apply::undo(&caso.db, lote, "x", true).unwrap()
        })
    };
    let por_que = |lista: &[records::Line]| -> Vec<String> {
        lista
            .iter()
            .map(|l| format!("{} · {}", l.label, l.notes.join(" ")))
            .collect()
    };
    let cerrada = "No está al alcance de quien deshace la importación y se conserva.";
    // Luis cambia su ficha y crea otra. Las dos pasan después a Rosa.
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "telefono"],
        &["Propia", "ficha1@example.org", "611 111 111"],
    ];
    let caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["phone"]);
    let (a, _) = caso.comprobar(&comercial());
    let lote = caso.guardar(&comercial(), &a).unwrap();
    caso.toca(TABLE, 1, &(), |c| c["assigned"] = "rosa".into());
    let importado = caso.fichas()[0].phone.clone();
    let hecho = deshace(&caso, &comercial(), lote);
    assert_eq!(por_que(&hecho.kept), [format!("Propia · {cerrada}")]);
    assert_eq!(caso.fichas()[0].phone, importado);
    // Queda pendiente, y quien la alcanza lo termina.
    assert_eq!(caso.diario(lote).changed.len(), 1);
    let hecho = deshace(&caso, &ana, lote);
    assert!(hecho.kept.is_empty());
    assert_eq!(caso.fichas()[0].phone, "+34 600 000 001");
    // Quien solo importa leads no retira los clientes del mismo lote.
    let filas: &[&[&'static str]] = &[&["nombre", "estado"], &["Uno", ""], &["Dos", "Cliente"]];
    let caso = Caso::new(Kind::Clients, &[], filas);
    let (a, _) = caso.comprobar(&ana);
    let lote = caso.guardar(&ana, &a).unwrap();
    let hecho = deshace(&caso, &Principal::role("marta", "marketing"), lote);
    assert_eq!(por_que(&hecho.kept), [format!("Dos · {cerrada}")]);
    let quedan = caso.fichas();
    assert_eq!((quedan.len(), quedan[0].name.as_str()), (1, "Dos"));
    deshace(&caso, &ana, lote);
    assert!(caso.fichas().is_empty());
    // Una oportunidad y un proyecto, tampoco, si su cliente es ahora de otra persona.
    let ventas: &[&[&'static str]] = &[&["nombre", "cliente"], &["Nueva", "Propia"]];
    let obras: &[&[&'static str]] = &[&["proyecto", "cliente"], &["Obra", "Propia"]];
    for (kind, filas) in [(Kind::Deals, ventas), (Kind::Projects, obras)] {
        let caso = Caso::new(kind, &dos(), filas);
        let (a, _) = caso.comprobar(&comercial());
        let lote = caso.guardar(&comercial(), &a).unwrap();
        caso.toca(TABLE, 1, &(), |c| c["assigned"] = "rosa".into());
        let hecho = deshace(&caso, &comercial(), lote);
        assert!(hecho.removed.is_empty());
        assert!(por_que(&hecho.kept)[0].ends_with(cerrada));
        assert_eq!(deshace(&caso, &ana, lote).removed.len(), 1);
    }
}
#[test]
fn deshacer_mira_el_permiso_antes_de_cambiar_la_fase() {
    // Ve oportunidades y clientes, pero no leads: al devolver la fase, la ficha deja de verla.
    let quien = luis(&[
        (M::Contactos, &[A::Ver], perms::ALL),
        (M::Oportunidades, &[A::Ver, A::Importar], perms::ALL),
    ]);
    let filas: &[&[&'static str]] = &[&["nombre", "cliente"], &["Nueva", "Lead"]];
    let caso = Caso::new(Kind::Deals, &[sin_ventas(lead(1, "Lead", ""))], filas);
    let ana = Principal::owner("ana");
    let (a, _) = caso.comprobar(&ana);
    let lote = caso.guardar(&ana, &a).unwrap();
    assert_eq!(caso.fichas()[0].stage, Stage::Deal);
    let hecho = USER.sync_scope(quien, || apply::undo(&caso.db, lote, "x", true).unwrap());
    assert_eq!((hecho.removed.len(), hecho.kept.len()), (1, 0));
    let c = caso.fichas().remove(0);
    assert_eq!((c.stage, c.deals.len()), (Stage::Lead, 0));
}
#[test]
fn los_proyectos_ajenos_no_se_descubren() {
    let filas: &[&[&'static str]] = &[
        &["proyecto", "id_externo"],
        &["Reforma", ""],
        &["Otro", "K-1"],
    ];
    let caso = Caso::new(Kind::Projects, &dos(), filas);
    let proyecto = kanban::Project::imported(
        kanban::Sheet {
            title: "Reforma".into(),
            assigned: "rosa".into(),
            ext: "K-1".into(),
            ..Default::default()
        },
        String::new(),
    );
    caso.ajusta(|s| s["projects"]["K-01"] = serde_json::to_value(proyecto).unwrap());
    let (_, rows) = caso.comprobar(&comercial());
    assert!(rows[0].s == Outcome::New && rows[0].issues.is_empty());
    omitida(&rows[1], HIDDEN);
    // A quien lo ve, la primera le dice que ya está, y por eso la segunda, que lleva su código, es otro.
    let ana = Principal::owner("ana");
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!((rows[0].s, rows[1].s), (Outcome::Duplicate, Outcome::New));
    let solo: &[&[&'static str]] = &[filas[0], filas[2]];
    let otro = Caso::new(Kind::Projects, &dos(), solo);
    std::fs::copy(&otro.input.rows, &caso.input.rows).unwrap();
    por_decidir(&caso.comprobar(&ana).1[0], "el nombre");
}
#[test]
fn solo_una_fila_cambia_cada_registro() {
    let ana = Principal::owner("ana");
    let ya = |r: &Review, fila: u32| {
        assert_eq!((r.s, r.act), (Outcome::Duplicate, Action::Skip));
        let aviso = format!("La fila {fila} de este archivo ya actualiza este registro");
        assert!(avisos(r).iter().any(|a| a.starts_with(&aviso)));
        let mut diferencias = r.dup.iter().flat_map(|d| &d.diffs);
        assert!(diferencias.all(|d| !d.3), "nada se cambiará");
    };
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "id_crm"],
        &["Primera", "ficha1@example.org", "1"],
        &["Segunda", "ficha1@example.org", "1"],
        &["Tercera", "", "1"],
        // La otra ficha no tiene nada que ver.
        &["Secreta Gil", "ficha2@example.org", ""],
        &["Secreta Gil Mas", "ficha2@example.org", ""],
    ];
    let mut caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["name"]);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!((a.counts.update, a.counts.dup), (2, 3));
    ya(&rows[1], 2);
    ya(&rows[2], 2);
    ya(&rows[4], 5);
    assert_eq!(caso.plan().len(), 2);
    caso.guardar(&ana, &a).unwrap();
    let nombres = |caso: &Caso| caso.fichas().iter().map(|c| c.name.clone()).collect();
    let quedan: Vec<String> = nombres(&caso);
    assert_eq!(quedan, ["Primera", "Secreta Gil"]);
    // Si la primera se omite, vale la siguiente.
    caso.input.decisions.insert(2, Action::Skip);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!(rows[1].s, Outcome::Updated);
    ya(&rows[2], 3);
    caso.guardar(&ana, &a).unwrap();
    let quedan: Vec<String> = nombres(&caso);
    assert_eq!(quedan, ["Segunda", "Secreta Gil"]);
    // Dos parecidas por teléfono, decididas a mano: la que se omite aún se puede crear aparte.
    let filas: &[&[&'static str]] = &[
        &["nombre", "telefono", "ciudad"],
        &["Uno", "600000001", "Lugo"],
        &["Otro", "600000001", "Vigo"],
    ];
    let mut caso = Caso::new(Kind::Clients, &dos(), filas);
    caso.input.decisions = HashMap::from([(2, Action::Fill), (3, Action::Fill)]);
    let (a, rows) = caso.comprobar(&ana);
    ya(&rows[1], 2);
    assert_eq!(rows[1].can, [Action::Create, Action::Skip]);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(caso.fichas()[0].profile.city, "Lugo");
    // Dos oportunidades de la misma ficha son dos registros.
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "importe", "id_externo"],
        &["Web", "Propia", "100", "O-1"],
        &["Tienda", "Propia", "200", ""],
        &["Web", "Propia", "300", "O-1"],
    ];
    let mut fichas = dos();
    fichas[0].deals.push(Deal {
        id: 2,
        name: "Tienda".into(),
        ..Default::default()
    });
    let caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &["amount"]);
    let (a, rows) = caso.comprobar(&ana);
    ya(&rows[2], 2);
    caso.guardar(&ana, &a).unwrap();
    let importes: Vec<i64> = caso.fichas()[0].deals.iter().map(|d| d.amount).collect();
    assert_eq!(importes, [10_000, 20_000]);
}
#[test]
fn un_correo_no_acaba_en_dos_fichas() {
    let ana = Principal::owner("ana");
    let otra_fila = "El correo de esta fila ya lo usa la fila 2 de este archivo y no se cambiará.";
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "id_crm"],
        &["Propia", "nuevo@example.org", "1"],
        &["Cambiada", "nuevo@example.org", "2"],
        &["Tercera", "nuevo@example.org", ""],
        // La misma ficha con el mismo correo no es otra: se omite por repetida, no por el correo.
        &["Propia", "nuevo@example.org", "1"],
    ];
    let caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["name", "email"]);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!(avisos(&rows[1]), [otra_fila]);
    // Otra persona con el mismo correo entra sin él.
    let sin_el = "El correo de esta fila ya lo usa la fila 2 de este archivo y no se guardará.";
    assert_eq!((rows[2].s, avisos(&rows[2])), (Outcome::New, vec![sin_el]));
    assert!(!avisos(&rows[3]).contains(&otra_fila));
    caso.guardar(&ana, &a).unwrap();
    let fichas = caso.fichas();
    let correos: Vec<&str> = fichas.iter().map(|c| c.email.as_str()).collect();
    assert_eq!(correos, ["nuevo@example.org", "ficha2@example.org", ""]);
    assert_eq!(fichas[1].name, "Cambiada");
}
#[test]
fn no_se_dice_que_un_dato_es_de_una_ficha_ajena() {
    // Su propia ficha, citada por su identificador, con los datos de la 2, que no ve. El NIF lo pueden
    // compartir: se pone, y solo se avisa a quien ve la otra.
    let filas: &[&[&'static str]] = &[
        &["nombre", "id_crm", "email", "nif", "id_externo"],
        &["Propia", "1", "ficha2@example.org", NIF[1], "E-2"],
    ];
    let campos = ["email", "tax", "ext"];
    let caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &campos);
    for (quien, why, compartido) in [
        (comercial(), "no se puede usar", None),
        (
            Principal::owner("ana"),
            "pertenece a otra ficha",
            Some(NIF_COMPARTIDO),
        ),
    ] {
        let (_, rows) = caso.comprobar(&quien);
        let mut esperado = ["El correo", "El identificador externo"]
            .map(|que| format!("{que} de esta fila {why} y no se cambiará."))
            .to_vec();
        esperado.extend(compartido.map(str::to_owned));
        assert_eq!(avisos(&rows[0]), esperado);
        let plan = caso.plan();
        let [Op::PatchContact { id: 1, set, .. }] = &plan[..] else {
            panic!("un solo cambio")
        };
        assert_eq!(*set, [("tax".to_owned(), NIF[1].to_owned())]);
    }
    // A quien no ve los NIF no se le dice nada del suyo.
    let (_, rows) = caso.comprobar(&sin_ver(&[Field::Fiscal]));
    assert!(!avisos(&rows[0]).iter().any(|a| a.starts_with("El NIF")));
}
const NIF_COMPARTIDO: &str =
    "El NIF de esta fila también lo tiene otra ficha. Comprueba que sean de la misma empresa.";
/// Dos fichas de la misma empresa, sin NIF.
fn companeros() -> [Contact; 2] {
    dos().map(|mut c| {
        c.company = "Taller S.L.".into();
        c.profile.tax.clear();
        c.assigned.clear();
        c
    })
}
#[test]
fn dos_fichas_de_una_empresa_reciben_el_mismo_nif() {
    let ana = Principal::owner("ana");
    let nif = NIF[2];
    let nifs = |caso: &Caso| -> Vec<String> {
        let fichas = caso.fichas().into_iter();
        fichas.map(|c| c.profile.tax).collect()
    };
    for act in [Action::Update, Action::Fill] {
        let filas: &[&[&'static str]] = &[
            &["nombre", "email", "nif"],
            &["Propia", "ficha1@example.org", nif],
            &["Secreta", "ficha2@example.org", nif],
            // Este no es de ninguna: es otra persona de la empresa y entra, con su aviso.
            &["Tercera", "", nif],
        ];
        let caso = Caso::new(Kind::Clients, &companeros(), filas).con(act, &["tax"]);
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!((rows[0].s, rows[1].s), (Outcome::Updated, Outcome::Updated));
        assert!(rows[..2].iter().all(|r| r.issues.is_empty()));
        let repite = "El NIF de esta fila también lo trae la fila 2 de este archivo. Comprueba que sean de la misma empresa.";
        assert_eq!((rows[2].s, avisos(&rows[2])), (Outcome::New, vec![repite]));
        caso.guardar(&ana, &a).unwrap();
        assert_eq!(nifs(&caso), [nif, nif, nif]);
        // Con el NIF ya puesto en las tres, cada fila sigue siendo de la suya.
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!((a.counts.dup, a.counts.new), (3, 0));
        for (r, id) in rows.iter().zip(["1", "2", "3"]) {
            assert_eq!(r.dup.as_ref().unwrap().id, id);
        }
    }
    // El que ya tiene una compañera también se pone, y se avisa.
    let mut fichas = companeros();
    fichas[0].profile.tax = nif.into();
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "nif"],
        &["Secreta", "ficha2@example.org", nif],
    ];
    let caso = Caso::new(Kind::Clients, &fichas, filas).con(Action::Fill, &[]);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!(avisos(&rows[0]), [NIF_COMPARTIDO]);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(nifs(&caso), [nif, nif]);
    // Si la compañera es de una ficha que la persona no ve, se pone igual y no se dice.
    let mut suya = fichas.clone();
    suya[0].assigned = "rosa".into();
    suya[1].assigned = "luis".into();
    let caso = Caso::new(Kind::Clients, &suya, filas).con(Action::Fill, &[]);
    let (a, rows) = caso.comprobar(&comercial());
    assert_eq!((rows[0].s, rows[0].issues.len()), (Outcome::Updated, 0));
    caso.guardar(&comercial(), &a).unwrap();
    assert_eq!(nifs(&caso), [nif, nif]);
    // Pero si la ficha que dice el correo ya tiene uno distinto, no se sabe de cuál es la fila.
    fichas[1].profile.tax = NIF[1].into();
    let caso = Caso::new(Kind::Clients, &fichas, filas).con(Action::Update, &["tax"]);
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!(
        (rows[0].s, &rows[0].can[..]),
        (Outcome::Undecided, &[Action::Create, Action::Skip][..])
    );
}
#[test]
fn una_ficha_que_solo_se_parece_tambien_recibe_el_nif_de_su_empresa() {
    let ana = Principal::owner("ana");
    let nif = NIF[2];
    let filas: &[&[&'static str]] = &[
        &["nombre", "empresa", "telefono", "nif"],
        &["Propia", "Taller", "", nif],
        // Con otro teléfono, puede ser otra que se llama igual.
        &["Secreta", "Taller", "600000009", nif],
        &["Propia", "Taller S.L.", "", nif],
        &["Tercera", "Taller", "", nif],
    ];
    let mut caso = Caso::new(Kind::Clients, &companeros(), filas).con(Action::Fill, &[]);
    let (_, rows) = caso.comprobar(&ana);
    // La primera es la suya: se llama igual, en la misma empresa, y nada lo contradice.
    let dup = rows[0].dup.as_ref().unwrap();
    assert_eq!((rows[0].s, dup.weak), (Outcome::Updated, false));
    assert_eq!(dup.by, "el nombre y la empresa");
    // Se parece a la otra ficha del CRM: se decide como si no hubiera más filas.
    let dup = rows[1].dup.as_ref().unwrap();
    assert_eq!((rows[1].s, dup.row), (Outcome::Undecided, 0));
    assert_eq!(
        (dup.label.as_str(), dup.weak),
        ("Secreta · Taller S.L.", true)
    );
    assert_eq!(dup.but, "el teléfono ni en el NIF");
    // La que ya ha cambiado otra fila se omite, y la que no se parece a ninguna es otra persona.
    assert_eq!(rows[2].dup.as_ref().unwrap().id, "1");
    assert!(avisos(&rows[2])[0].starts_with("La fila 2 de este archivo ya actualiza"));
    assert_eq!((rows[3].s, rows[3].dup.is_none()), (Outcome::New, true));
    // Crear aparte las parecidas crea también esa, y se avisa de que las tres traen el mismo NIF.
    caso.input.policy.weak = Action::Create;
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!((a.counts.new, a.counts.dup), (2, 1));
    let repite = "El NIF de esta fila también lo trae la fila 2 de este archivo. Comprueba que sean de la misma empresa.";
    assert!([1, 3].iter().all(|i| avisos(&rows[*i]).contains(&repite)));
    caso.input.decisions.insert(3, Action::Fill);
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    assert!(caso.fichas().iter().all(|c| c.profile.tax == nif));
}
#[test]
fn el_correo_que_propone_un_comercial_no_se_guarda_sin_revisar() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "id_crm", "email"],
        &["Propia", "1", "otro@example.org"],
        &["Nueva", "", "nueva@example.org"],
    ];
    for fila in [1, 2] {
        let caso = Caso::new(Kind::Clients, &dos(), &[filas[0], filas[fila]])
            .con(Action::Update, &["email"]);
        // Lo que comprobó quien las ve todas pone el correo directamente: no vale para él.
        let (a, _) = caso.comprobar(&Principal::owner("ana"));
        assert_eq!(caso.guardar(&comercial(), &a).unwrap_err(), apply::STALE);
        let (a, _) = caso.comprobar(&comercial());
        caso.guardar(&comercial(), &a).unwrap();
        let fichas = caso.fichas();
        let c = &fichas[if fila == 1 { 0 } else { 2 }];
        let antes = if fila == 1 { "ficha1@example.org" } else { "" };
        assert_eq!(
            (c.email.as_str(), c.pending_email.as_str()),
            (antes, filas[fila][2])
        );
    }
}
#[test]
fn deshacer_no_dice_de_quien_es_ahora_un_correo() {
    let filas: &[&[&'static str]] = &[
        &["nombre", "id_crm", "email"],
        &["Propia", "1", "otro@example.org"],
    ];
    for (quien, motivo) in [
        (comercial(), "No se puede devolver el correo que tenía"),
        (Principal::owner("ana"), "lo usa ahora otra ficha"),
    ] {
        let caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["email"]);
        let ana = Principal::owner("ana");
        let (a, _) = caso.comprobar(&ana);
        let lote = caso.guardar(&ana, &a).unwrap();
        caso.toca(TABLE, 2, &(), |c| c["email"] = "ficha1@example.org".into());
        let hecho = USER.sync_scope(quien, || apply::undo(&caso.db, lote, "x", true).unwrap());
        assert_eq!((hecho.restored.len(), hecho.kept.len()), (0, 1));
        assert!(hecho.kept[0].notes[0].contains(motivo));
        assert_eq!(caso.fichas()[0].email, "otro@example.org");
        assert_eq!(caso.diario(lote).changed[0].fields.len(), 1);
    }
}
#[test]
fn el_diario_no_crece_con_lo_que_no_se_importa() {
    let ana = Principal::owner("ana");
    let largo: &'static str = "x".repeat(1200).leak();
    // Con nombres distintos: las que son iguales en todo solo entran una vez.
    let nombre = |i| -> &'static str { format!("Nueva {i}").leak() };
    let nuevas: Vec<_> = (0..4_000)
        .map(|i| [nombre(i), largo, largo, largo, largo])
        .collect();
    let campos: &[&str] = &["nombre", "telefono", "telefono2", "web", "nif"];
    let mut filas = vec![campos];
    filas.extend(nuevas.iter().map(|f| &f[..]));
    let mut caso = Caso::new(Kind::Clients, &[], &filas);
    caso.input.policy.lenient = true;
    let (a, _) = caso.comprobar(&ana);
    let diario = caso.diario(caso.guardar(&ana, &a).unwrap());
    // Consta que a cada fila le falta algo, y de las que caben, qué traía.
    assert_eq!(diario.lost.len(), 4_000);
    assert!(diario.lost[0].notes.len() == 4 && diario.lost[0].notes[0].contains("xxx"));
    assert!(diario.lost[3_999].notes[0].contains("sigue en el archivo original"));
    let ocupa = records::json(&diario.lost).unwrap().len();
    assert!(ocupa < 3_000_000, "{ocupa} bytes");
    let notas = caso.fichas()[0].profile.notes.len();
    assert!(notas < 1_000, "{notas} en las observaciones");
}
#[test]
fn lo_que_no_se_importa_no_pisa_las_observaciones() {
    let ana = Principal::owner("ana");
    let filas: &[&[&'static str]] = &[
        &["nombre", "email", "telefono", "nif", "cp"],
        &[
            "Propia",
            "ficha1@example.org; otro@example.org",
            "a gritos",
            "12345678A",
            "1",
        ],
        &[
            "Nueva",
            "nueva@example.org; otra@example.org",
            "a voces",
            "12345678A",
            "1",
        ],
    ];
    let todo = ["name", "phone", "tax", "notes"];
    let mut caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &todo);
    caso.input.policy.lenient = true;
    let (a, rows) = caso.comprobar(&ana);
    // No hay nada que cambiar en la que ya estaba, y sus datos descartados salen en los avisos.
    assert_eq!((a.counts.dup, a.counts.new, a.counts.update), (1, 1, 0));
    assert!(avisos(&rows[0]).join(" ").contains("«otro@example.org»"));
    let lote = caso.guardar(&ana, &a).unwrap();
    let fichas = caso.fichas();
    assert_eq!(fichas[0].profile.notes, "Nota de 1");
    // En la nueva se anota lo que ve cualquiera; lo fiscal, solo en el informe.
    assert_eq!(
        fichas[2].profile.notes,
        "No importado · Otros correos: otra@example.org\nNo importado · Teléfono: a voces"
    );
    let diario = caso.diario(lote);
    assert_eq!((diario.lost.len(), diario.lost[0].row), (1, 3));
    let perdido = diario.lost[0].notes.join(" · ");
    assert!(perdido.contains("NIF/CIF: 12345678A · ") && perdido.contains("Código postal: 1"));
}
#[test]
fn la_comprobacion_solo_caduca_con_lo_que_consulta() {
    let ana = Principal::owner("ana");
    let producto = serde_json::json!({"id": 1, "name": "Tarifa", "unit": 1, "rate": 21, "active": true, "reference": "R-1"});
    let prueba =
        |kind: Kind, filas: &[&[&'static str]], que: &str, vale: bool, cambio: &dyn Fn(&Caso)| {
            let caso =
                Caso::new(kind, &dos(), filas).con(Action::Update, &["name", "stage", "unit"]);
            caso.toca(sales::PRODUCTS, 1, &producto, |_| {});
            let (a, _) = caso.comprobar(&ana);
            cambio(&caso);
            let guardado = caso.guardar(&ana, &a);
            let esperado = if vale {
                Ok(1)
            } else {
                Err(apply::STALE.to_owned())
            };
            assert_eq!(guardado, esperado, "{kind:?}: {que}");
        };
    let apunte = |c: &Caso| {
        c.ajusta(|s| {
            s["audit"] = serde_json::json!(["x"]);
            s["usage"]["blocked"] = 3.into();
            s["goals"]["2030-01"] = 5.into();
        })
    };
    let proyecto = |c: &Caso| {
        c.ajusta(|s| {
            s["projects"]["K-9"] = serde_json::to_value(kanban::Project::default()).unwrap()
        })
    };
    let columna = |c: &Caso| c.ajusta(|s| s["columns"] = serde_json::json!(["Una", "Dos"]));
    let factura = |c: &Caso| {
        c.ajusta(|s| {
            s["invoices"]["P-1"] = serde_json::json!({
                "reference": "H-7", "date": "2030-01-10", "total": 1, "payment": "Pendiente"
            })
        })
    };
    let historico = |c: &Caso| c.toca(records::PAST, 7, &Past::default(), |_| {});
    let tarifa = |c: &Caso| c.toca(sales::PRODUCTS, 1, &producto, |p| p["unit"] = 9.into());
    let ficha = |id: u64, campo: &'static str, v: serde_json::Value| {
        move |c: &Caso| {
            c.toca(TABLE, id, &ficha(3, "Llegada", ""), |f| {
                let (padre, clave) = campo.rsplit_once('/').unwrap();
                f.pointer_mut(padre).unwrap()[clave] = v.clone()
            })
        }
    };
    let nota = |id| ficha(id, "/history", serde_json::json!(["Nota"]));
    let clientes: &[&[&'static str]] = &[
        &["nombre", "email"],
        &["Propia Gil", "ficha1@example.org"],
        &["Otra", "otra@example.org"],
    ];
    let ventas: &[&[&'static str]] = &[&["nombre", "cliente"], &["Nueva", "Propia"]];
    let obras: &[&[&'static str]] = &[&["proyecto", "cliente"], &["Nuevo", "Propia"]];
    let facturas: &[&[&'static str]] = &[
        &["numero", "cliente", "emision", "total"],
        &["H-7", "Propia", "2030-01-10", "10"],
    ];
    let tarifas: &[&[&'static str]] = &[
        &["referencia", "nombre", "precio"],
        &["R-1", "Tarifa", "20"],
        &["R-2", "Otra", "20"],
    ];
    for (kind, filas) in [
        (Kind::Clients, clientes),
        (Kind::Deals, ventas),
        (Kind::Projects, obras),
        (Kind::Invoices, facturas),
    ] {
        prueba(kind, filas, "auditoría y consumo de IA", true, &apunte);
        prueba(kind, filas, "precio del catálogo", true, &tarifa);
        prueba(kind, filas, "nota en otra ficha", true, &nota(2));
        for (campo, v) in [
            ("/email", "x@example.org".into()),
            ("/pending_email", "x@example.org".into()),
            ("/phone", "611 111 111".into()),
            ("/name", "Otro nombre".into()),
            ("/company", "Otra empresa".into()),
            ("/stage", "Archivado".into()),
            ("/assigned", "luis".into()),
            ("/shared", serde_json::json!(["luis"])),
            ("/profile/phone2", "611 222 333".into()),
            ("/profile/tax", NIF[2].into()),
            ("/profile/ext", "E-9".into()),
            ("/deals/0/name", "Otra".into()),
            ("/deals/0/ext", "O-9".into()),
        ] {
            prueba(kind, filas, campo, false, &ficha(2, campo, v));
        }
        prueba(kind, filas, "ficha nueva", false, &nota(3));
        prueba(kind, filas, "proyecto", kind != Kind::Projects, &proyecto);
        prueba(kind, filas, "columna", kind != Kind::Projects, &columna);
        prueba(
            kind,
            filas,
            "factura registrada",
            kind != Kind::Invoices,
            &factura,
        );
        prueba(kind, filas, "histórico", kind != Kind::Invoices, &historico);
        // La ficha que se va a cambiar se compara entera.
        prueba(
            kind,
            filas,
            "nota en la suya",
            kind != Kind::Clients,
            &nota(1),
        );
    }
    prueba(Kind::Products, tarifas, "auditoría", true, &apunte);
    prueba(Kind::Products, tarifas, "ficha nueva", true, &nota(3));
    prueba(Kind::Products, tarifas, "proyecto", true, &proyecto);
    prueba(Kind::Products, tarifas, "precio", false, &tarifa);
}
/// Una factura del histórico: base 1.000, IVA 210, retención 150 y 100 cobrados.
fn factura() -> Past {
    Past {
        id: 1,
        number: "H-1".into(),
        name: "Propia".into(),
        date: "2030-01-10".into(),
        detail: true,
        base: 100_000,
        vat: 21_000,
        withheld: 15_000,
        total: 106_000,
        state: PastState::Pending,
        paid: 10_000,
        ext: "F-1".into(),
        ..Default::default()
    }
}
#[test]
fn lo_que_no_trae_el_archivo_no_cambia_lo_que_hay() {
    let ana = Principal::owner("ana");
    let diferencias = |r: &Review| -> Vec<String> {
        let diffs = r.dup.iter().flat_map(|d| &d.diffs);
        diffs
            .map(|d| format!("{}: {} → {}", d.0, d.1, d.2))
            .collect()
    };
    let producto = serde_json::json!({"id": 1, "name": "Tarifa", "unit": 2000, "rate": 4, "active": false, "reference": "R-1"});
    let sin_columna: &[&[&'static str]] = &[
        &["referencia", "nombre", "precio"],
        &["R-1", "Tarifa", "20"],
        &["R-2", "Nueva", "20"],
    ];
    let vacia: &[&[&'static str]] = &[
        &["referencia", "nombre", "precio", "iva", "activo"],
        &["R-1", "Tarifa", "20", "", ""],
        &["R-2", "Nueva", "20", "", ""],
    ];
    for clear in [false, true] {
        for filas in [sin_columna, vacia] {
            let campos = ["name", "unit", "rate", "active"];
            let mut caso = Caso::new(Kind::Products, &[], filas).con(Action::Update, &campos);
            caso.input.policy.clear = clear;
            caso.input.policy.default_rate = 10;
            caso.toca(sales::PRODUCTS, 1, &producto, |_| {});
            let (a, rows) = caso.comprobar(&ana);
            assert_eq!(diferencias(&rows[0]), Vec::<String>::new());
            assert_eq!((a.counts.dup, a.counts.new), (1, 1));
            // El valor por defecto es para los nuevos.
            caso.guardar(&ana, &a).unwrap();
            let quedan: Vec<sales::Product> = records::list(&caso.db, sales::PRODUCTS).unwrap();
            let quedan: Vec<_> = quedan.iter().map(|p| (p.rate, p.active)).collect();
            assert_eq!(quedan, [(4, false), (10, true)]);
        }
    }
    // El estado de una oportunidad: la que ya está ganada no se reabre; la nueva nace abierta.
    let sin_columna: &[&[&'static str]] = &[
        &["nombre", "cliente"],
        &["Web", "Propia"],
        &["Nueva", "Propia"],
    ];
    let vacia: &[&[&'static str]] = &[
        &["nombre", "cliente", "estado"],
        &["Web", "Propia", ""],
        &["Nueva", "Propia", ""],
    ];
    for filas in [sin_columna, vacia] {
        let mut fichas = dos();
        fichas[0].deals[0].status = DealStatus::Won;
        let mut caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &["status"]);
        caso.input.policy.clear = true;
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!(diferencias(&rows[0]), Vec::<String>::new());
        caso.guardar(&ana, &a).unwrap();
        let ventas: Vec<_> = caso.fichas()[0].deals.iter().map(|d| d.status).collect();
        assert_eq!(ventas, [DealStatus::Won, DealStatus::Open]);
    }
    // El nombre de una ficha nueva puede salir de sus apellidos, de su empresa o de su contacto; el de una que
    // está, no.
    let empresa: &[&[&'static str]] = &[
        &["empresa", "email"],
        &["Taller", "ficha1@example.org"],
        &["Tienda", "otra@example.org"],
    ];
    let persona: &[&[&'static str]] = &[
        &["nombre", "persona", "email"],
        &["", "Pepa", "ficha1@example.org"],
        &["", "Juan", "otra@example.org"],
    ];
    let sin_nombre: &[&[&'static str]] = &[
        &["nombre", "apellidos", "email"],
        &["", "Puig", "ficha1@example.org"],
        &["", "Sanz", "otra@example.org"],
    ];
    let apellidos: &[&[&'static str]] = &[
        &["apellidos", "email", "empresa"],
        &["Puig", "ficha1@example.org", "Taller"],
        &["Sanz", "otra@example.org", ""],
    ];
    let taller = "Empresa:  → Taller";
    for (filas, cambia, nueva) in [
        (empresa, vec![taller], "Tienda"),
        (persona, vec!["Persona de contacto:  → Pepa"], "Juan"),
        (sin_nombre, vec![], "Sanz"),
        (apellidos, vec![taller], "Sanz"),
    ] {
        let campos = ["name", "company", "person"];
        let mut caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &campos);
        caso.input.policy.clear = true;
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!(diferencias(&rows[0]), cambia);
        caso.guardar(&ana, &a).unwrap();
        let fichas = caso.fichas();
        let nombres: Vec<&str> = fichas.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(nombres, ["Propia", "Secreta", nueva]);
        assert_eq!(fichas[2].profile.person, "");
        // Volver a importar el mismo archivo no cambia nada, tampoco al completar.
        caso.input.policy.dup = Action::Fill;
        let (a, _) = caso.comprobar(&ana);
        assert_eq!((a.counts.dup, a.counts.update), (2, 0), "{nueva}");
    }
}
/// La misma, de la que solo se sabe el total: 500.
fn sin_desglose() -> Past {
    Past {
        detail: false,
        base: 0,
        vat: 0,
        withheld: 0,
        total: 50_000,
        paid: 0,
        ..factura()
    }
}
/// Lo que cambia en esa factura una fila con estas columnas, además de las obligatorias, y cómo se revisa.
fn cambia_factura(
    quien: &Principal,
    guardada: Past,
    clear: bool,
    columnas: &[&'static str],
    fila: &[&'static str],
) -> (Set, Review) {
    let columnas = [&["numero", "cliente", "emision"], columnas].concat();
    let fila = [&["H-1", "Propia", "2030-01-10"], fila].concat();
    let mut caso = Caso::new(Kind::Invoices, &dos(), &[&columnas, &fila]);
    let campos = [
        "base", "vat", "withheld", "total", "state", "paid", "number", "date",
    ];
    caso = caso.con(Action::Update, &campos);
    caso.input.policy.clear = clear;
    caso.toca(records::PAST, 1, &guardada, |_| {});
    let row = caso.comprobar(quien).1.remove(0);
    let set = match caso.plan().pop() {
        Some(Op::PatchPast { set, .. }) => set,
        _ => vec![],
    };
    (set, row)
}
fn set(pares: &[(&str, &str)]) -> Set {
    let dos = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
    pares.iter().map(dos).collect()
}
#[test]
fn una_factura_conserva_los_importes_que_no_trae_el_archivo() {
    let ana = Principal::owner("ana");
    let cambios =
        |guardada: Past, clear: bool, columnas: &[&'static str], fila: &[&'static str]| {
            let (set, row) = cambia_factura(&ana, guardada, clear, columnas, fila);
            assert_ne!(row.s, Outcome::Failed, "{:?}", avisos(&row));
            set
        };
    let nada = set(&[]);
    for clear in [false, true] {
        let con = |columnas, fila| cambios(factura(), clear, columnas, fila);
        // El total se calcula con el IVA y la retención que ya constan.
        assert_eq!(con(&["base"], &["1000"]), nada);
        assert_eq!(con(&["base", "iva"], &["1000", "210"]), nada);
        assert_eq!(
            con(&["base", "iva"], &["2000", "420"]),
            set(&[("base", "200000"), ("vat", "42000"), ("total", "227000")])
        );
        // «Pendiente» no dice que no se haya cobrado nada. Un tipo de IVA sin base no da la cuota.
        assert_eq!(con(&["total", "estado"], &["1060", "Pendiente"]), nada);
        assert_eq!(con(&["total", "iva_pct"], &["1060", "21"]), nada);
        // «Cobrada» sí dice cuánto, aunque falte el total.
        assert_eq!(
            con(&["base", "estado"], &["1000", "Cobrada"]),
            set(&[("state", "Cobrada"), ("paid", "106000")])
        );
        let cobrada = Past {
            state: PastState::Paid,
            paid: 106_000,
            ..factura()
        };
        assert_eq!(
            cambios(cobrada, clear, &["total", "estado"], &["1060", "Pendiente"]),
            set(&[("state", "Pendiente"), ("paid", "0")])
        );
        // De una factura sin desglose no se sabe el IVA: el total que tiene es el bueno.
        assert_eq!(
            cambios(sin_desglose(), clear, &["base"], &["1000"]),
            set(&[("base", "100000")])
        );
    }
    // Un IVA vacío, con la casilla de vaciar, tampoco cuenta para el total.
    assert_eq!(
        cambios(factura(), true, &["base", "iva"], &["1000", ""]),
        set(&[("vat", ""), ("total", "85000")])
    );
}
#[test]
fn el_total_solo_se_calcula_y_se_comprueba_si_se_sabe_el_iva() {
    let ana = Principal::owner("ana");
    let con = |guardada: Past, columnas: &[&'static str], fila: &[&'static str]| {
        let (set, row) = cambia_factura(&ana, guardada, false, columnas, fila);
        let dice: Vec<String> = avisos(&row).into_iter().map(str::to_owned).collect();
        (row.s, set, dice.join(" "))
    };
    let cambia = |pares: &[(&str, &str)], dice: &str| (Outcome::Updated, set(pares), dice.into());
    let calculado =
        "Total: no viene en el archivo y se calcula como base + IVA − IRPF = 1.210,00 €.";
    // Sin desglose en el CRM, pero con el IVA en el archivo: que no traiga la retención es que no la hay.
    let importes = [("base", "100000"), ("vat", "21000"), ("total", "121000")];
    let desglose = [("detail_known", "1")];
    assert_eq!(
        con(sin_desglose(), &["base", "iva"], &["1000", "210"]),
        cambia(&[&importes[..], &desglose].concat(), calculado)
    );
    assert_eq!(
        con(sin_desglose(), &["base", "iva_pct"], &["1000", "21"]),
        cambia(&[&importes[..], &desglose].concat(), calculado)
    );
    let cobrada = [("state", "Cobrada"), ("paid", "121000")];
    assert_eq!(
        con(
            sin_desglose(),
            &["base", "iva", "estado"],
            &["1000", "210", "Cobrada"]
        ),
        cambia(&[&importes[..], &cobrada, &desglose].concat(), calculado)
    );
    // Sin el IVA en ninguno de los dos, se conserva el total y se avisa, salvo que ya sea el de la base.
    let conservado = "Total: no viene en el archivo y, sin el IVA, no se puede calcular. Se conserva el que tiene la factura, 500,00 €: comprueba que corresponde a esta base.";
    assert_eq!(
        con(sin_desglose(), &["base"], &["1000"]),
        cambia(&[("base", "100000")], conservado)
    );
    assert_eq!(
        con(sin_desglose(), &["base"], &["500"]),
        cambia(&[("base", "50000")], "")
    );
    // Y si viene el total, no se puede decir que no cuadre.
    assert_eq!(
        con(sin_desglose(), &["base", "total"], &["1000", "1210"]),
        cambia(&[("base", "100000"), ("total", "121000")], "")
    );
    // Con desglose, se comprueba con el IVA y la retención que constan.
    assert_eq!(
        con(
            factura(),
            &["base", "total", "estado"],
            &["1000", "1060", "Cobrada"]
        ),
        cambia(&[("state", "Cobrada"), ("paid", "106000")], "")
    );
    // Un archivo que cuadra por sí solo entra, pero se dice que con la retención de la factura no cuadra.
    assert_eq!(
        con(
            factura(),
            &["base", "iva", "total"],
            &["1000", "210", "1210"]
        ),
        cambia(
            &[("total", "121000")],
            "Total: el archivo dice 1.210,00 €, pero con el IVA o la retención que ya tiene la factura y el archivo no trae serían 1.060,00 €."
        )
    );
    for guardada in [factura(), sin_desglose()] {
        let (estado, _, dice) = con(guardada, &["base", "iva", "total"], &["1000", "210", "900"]);
        assert_eq!(estado, Outcome::Failed);
        assert!(dice.starts_with("Los importes no cuadran"), "{dice}");
    }
}
#[test]
fn hay_desglose_cuando_se_saben_la_base_y_el_iva() {
    let ana = Principal::owner("ana");
    let con = |guardada: Past, columnas: &[&'static str], fila: &[&'static str]| {
        cambia_factura(&ana, guardada, false, columnas, fila)
    };
    let importes: &[&'static str] = &["base", "iva", "total"];
    const DETALLE: &str = "detail_known";
    let hay = (DETALLE, "1");
    // Una exenta: el IVA es cero, pero se sabe.
    let (cambios, row) = con(sin_desglose(), importes, &["500", "0", "500"]);
    assert_eq!(cambios, set(&[("base", "50000"), hay]));
    let ultima = row.dup.unwrap().diffs.pop().unwrap();
    assert_eq!(ultima, ("Desglose".into(), "No".into(), "Sí".into(), true));
    // La base ya constaba.
    let con_base = || Past {
        base: 100_000,
        total: 121_000,
        ..sin_desglose()
    };
    let (cambios, _) = con(con_base(), &["iva", "total"], &["210", "1210"]);
    assert_eq!(cambios, set(&[("vat", "21000"), hay]));
    // Constan los dos sin marcar, porque entraron sin cuadrar: ya se enseñan, y volver a importarla no cambia nada.
    let sin_marcar = || Past {
        vat: 21_000,
        ..con_base()
    };
    let todo: &[&'static str] = &["1000", "210", "1210"];
    assert_eq!(con(sin_marcar(), importes, todo).0, set(&[]));
    // El total que falta se calcula con su IVA, como en las marcadas. Exenta, hay que marcarla.
    let (cambios, _) = con(sin_marcar(), &["base"], &["2000"]);
    assert_eq!(cambios, set(&[("base", "200000"), ("total", "221000")]));
    let (cambios, _) = con(sin_marcar(), importes, &["1210", "0", "1210"]);
    assert_eq!(cambios, set(&[("base", "121000"), ("vat", "0"), hay]));
    // Si deja de cuadrar, se dice.
    let (_, row) = con(sin_marcar(), &["total"], &["1300"]);
    let deja = "Total: la factura queda con 1.300,00 €, pero su base + IVA − IRPF suma 1.210,00 €. El desglose no se enseñará mientras no cuadre.";
    assert_eq!(avisos(&row), [deja]);
    // Si con ellos no sale el total que queda, sigue sin desglose y se dice.
    let retenida = || Past {
        total: 106_000,
        ..sin_desglose()
    };
    let dice = "Total: la factura queda con 1.060,00 €, pero su base + IVA − IRPF suma 1.210,00 €. El desglose no se enseñará mientras no cuadre.";
    let filas = |act, campos: &[&str], irpf| {
        let columnas = &["numero", "cliente", "emision", "base", "iva", "irpf"][..];
        let fila = &["H-1", "Propia", "2030-01-10", "1000", "210", irpf][..];
        let caso = Caso::new(Kind::Invoices, &dos(), &[columnas, fila]).con(act, campos);
        caso.toca(records::PAST, 1, &retenida(), |_| {});
        let row = caso.comprobar(&ana).1.remove(0);
        let avisado = avisos(&row).contains(&dice);
        let marcada = caso.plan().iter().any(|op| match op {
            Op::PatchPast { set, .. } => set.iter().any(|(k, _)| k == DETALLE),
            _ => false,
        });
        (row.s, avisado, marcada)
    };
    for (act, campos, irpf, avisado, marcada) in [
        (Action::Fill, &[][..], "", true, false),
        (Action::Fill, &[], "150", false, true),
        (Action::Update, &["base", "vat"], "", true, false),
        (Action::Update, &["base", "vat"], "150", true, false),
        (
            Action::Update,
            &["base", "vat", "withheld"],
            "150",
            false,
            true,
        ),
        (Action::Update, &["base", "vat", "total"], "", false, true),
    ] {
        let esperado = (Outcome::Updated, avisado, marcada);
        assert_eq!(filas(act, campos, irpf), esperado, "{act:?} {campos:?}");
    }
    assert!(
        !filas(Action::Skip, &[], "").1,
        "si no se cambia, no se avisa"
    );
    // Falta uno, o la fila no da ninguno: sigue sin desglose.
    let (cambios, _) = con(sin_desglose(), &["base", "total"], &["500", "500"]);
    assert_eq!(cambios, set(&[("base", "50000")]));
    assert_eq!(con(sin_marcar(), &["total"], &["1210"]).0, set(&[]));
    // Y no se dice nada a quien no ve los importes.
    let todos = perms::ALL;
    let sin_importes = persona("eva", &[(A::Ver, todos), (A::Importar, todos)], &[]);
    let (cambios, _) = cambia_factura(&sin_importes, sin_marcar(), false, importes, todo);
    assert_eq!(cambios, set(&[]));
    // Al completar vale lo mismo; sin elegir esos campos, no se marca. Deshacer la deja como estaba.
    let filas: &[&[&'static str]] = &[
        &["numero", "cliente", "emision", "base", "iva", "total"],
        &["H-1", "Propia", "2030-01-10", "1000", "210", "1210"],
    ];
    let guardada = Past {
        total: 121_000,
        ..sin_desglose()
    };
    for (act, campos, queda) in [
        (Action::Fill, &[][..], true),
        (Action::Update, &["base", "vat"], true),
        (Action::Update, &["total"], false),
    ] {
        let caso = Caso::new(Kind::Invoices, &dos(), filas).con(act, campos);
        caso.toca(records::PAST, 1, &guardada, |_| {});
        let (a, _) = caso.comprobar(&ana);
        let factura = || records::one::<Past>(&caso.db, records::PAST, 1);
        if queda {
            let lote = caso.guardar(&ana, &a).unwrap();
            let p = factura().unwrap().unwrap();
            assert_eq!((p.detail, p.base, p.vat), (true, 100_000, 21_000));
            USER.sync_scope(ana.clone(), || apply::undo(&caso.db, lote, "x", true))
                .unwrap();
        } else {
            assert!(caso.plan().is_empty());
        }
        assert!(factura().unwrap().unwrap() == guardada);
    }
}
#[test]
fn una_factura_anulada_solo_deja_de_estarlo_si_lo_dice_el_archivo() {
    let ana = Principal::owner("ana");
    let todo = perms::ALL;
    let sin_importes = persona("eva", &[(A::Ver, todo), (A::Importar, todo)], &[]);
    let guardada = |state: PastState, total: i64| Past {
        state,
        total,
        ..sin_desglose()
    };
    let nada = (Outcome::Duplicate, set(&[]));
    let casos: [(&[&'static str], &[&'static str]); 4] = [
        (&["total", "cobrado"], &["500", "0"]),
        (&["total", "estado", "cobrado"], &["500", "", "0"]),
        (&["total", "saldo"], &["500", "0"]),
        (&["total", "estado", "saldo"], &["500", "", "0"]),
    ];
    for (columnas, fila) in casos {
        for clear in [false, true] {
            for quien in [&ana, &sin_importes] {
                let anulada = guardada(PastState::Void, 50_000);
                let (set, row) = cambia_factura(quien, anulada, clear, columnas, fila);
                assert_eq!((row.s, set), nada, "{columnas:?}");
            }
        }
    }
    let con = |guardada: Past, columnas: &[&'static str], fila: &[&'static str]| {
        let (set, row) = cambia_factura(&ana, guardada, false, columnas, fila);
        (row.s, set)
    };
    let anulada = guardada(PastState::Void, 50_000);
    assert_eq!(
        con(anulada, &["total", "estado"], &["500", "Pendiente"]),
        (Outcome::Updated, set(&[("state", "Pendiente")]))
    );
    // Una cobrada de cero euros sigue cobrada.
    let gratis = guardada(PastState::Paid, 0);
    assert_eq!(con(gratis, &["total", "cobrado"], &["0", "0"]), nada);
}
#[test]
fn el_total_que_se_calcula_no_dice_los_importes_que_no_se_ven() {
    let filas: &[&[&'static str]] = &[
        &["numero", "cliente", "emision", "base"],
        &["H-1", "Propia", "2030-01-10", "1000"],
    ];
    let caso = Caso::new(Kind::Invoices, &dos(), filas).con(Action::Update, &["total"]);
    caso.toca(records::PAST, 1, &factura(), |_| {});
    let total = |quien: &Principal| avisos(&caso.comprobar(quien).1[0])[0].to_owned();
    assert!(total(&Principal::owner("ana")).ends_with("= 1.060,00 €."));
    let todo = perms::ALL;
    let sin_importes = persona("eva", &[(A::Ver, todo), (A::Importar, todo)], &[]);
    assert!(total(&sin_importes).ends_with("= 1.000,00 €."));
}
#[test]
fn un_identificador_es_de_una_sola_oportunidad_y_de_una_sola_factura() {
    let ana = Principal::owner("ana");
    let otra_fila = "El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se cambiará.";
    // Otra distinta que lo repite entra, pero sin él.
    let sin_el = |r: &Review| {
        assert_eq!((r.s, r.dup.is_none()), (Outcome::New, true));
        assert_eq!(avisos(r)[0], REPETIDO);
    };
    // La misma, con el mismo identificador o sin él, es un duplicado.
    let repetida = |r: &Review, fila: u32, por: &str| {
        assert_eq!(
            (r.s, r.can.clone()),
            (Outcome::Duplicate, vec![Action::Skip])
        );
        let dup = r.dup.as_ref().unwrap();
        assert_eq!((dup.row, dup.by.as_str()), (fila, por));
    };
    let mut fichas = dos();
    fichas[0].deals[0].ext.clear();
    let ventas = |filas: &[&[&'static str]]| {
        let columnas: &[&'static str] = &["nombre", "cliente", "id_externo"];
        let filas = [&[columnas], filas].concat();
        let caso = Caso::new(Kind::Deals, &fichas, &filas).con(Action::Fill, &[]);
        let (a, rows) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        let ventas = caso.fichas().into_iter().flat_map(|c| c.deals);
        let ids: Vec<String> = ventas.map(|d| d.ext).filter(|e| !e.is_empty()).collect();
        (rows, ids)
    };
    // Dos nuevas, aunque sean de clientes distintos.
    let (rows, ids) = ventas(&[
        &["Una", "Propia", "X-1"],
        &["Otra", "Secreta", "x-1"],
        &["Sin ID", "Propia", ""],
        &["Tampoco", "Propia", ""],
        &["otra", "Secreta", "X-1"],
        &["Una", "Propia", ""],
    ]);
    sin_el(&rows[1]);
    assert_eq!((rows[2].s, rows[3].s), (Outcome::New, Outcome::New));
    assert!(rows[2].issues.is_empty() && rows[3].issues.is_empty());
    repetida(&rows[4], 3, "el cliente y el nombre");
    repetida(&rows[5], 2, "el cliente y el nombre");
    assert_eq!(ids, ["X-1", "O-2"]);
    // Se lo da a la que ya estaba, y otra nueva lo repite. Y al revés.
    let (rows, ids) = ventas(&[&["Web", "Propia", "X-1"], &["Otra", "Propia", "X-1"]]);
    sin_el(&rows[1]);
    assert_eq!(ids, ["X-1", "O-2"]);
    let (rows, ids) = ventas(&[&["Otra", "Propia", "X-1"], &["Web", "Propia", "X-1"]]);
    assert_eq!(avisos(&rows[1]), [otra_fila]);
    assert_eq!(ids, ["X-1", "O-2"]);

    let facturas = |filas: &[&[&'static str]]| {
        let columnas: &[&'static str] = &["numero", "cliente", "emision", "total", "id_externo"];
        let filas = [&[columnas], filas].concat();
        let caso = Caso::new(Kind::Invoices, &dos(), &filas).con(Action::Update, &["ext"]);
        caso.toca(records::PAST, 1, &factura(), |_| {});
        let sin = Past {
            id: 2,
            number: "H-2".into(),
            ext: String::new(),
            ..factura()
        };
        caso.toca(records::PAST, 2, &sin, |_| {});
        let (a, rows) = caso.comprobar(&ana);
        if a.counts.importable() {
            caso.guardar(&ana, &a).unwrap();
        }
        let quedan: Vec<Past> = records::list(&caso.db, records::PAST).unwrap();
        let ids = quedan.into_iter().map(|p| p.ext);
        (rows, ids.filter(|e| !e.is_empty()).collect::<Vec<_>>())
    };
    let dia = "2030-01-10";
    let (rows, ids) = facturas(&[
        &["H-8", "Propia", dia, "10", "X-1"],
        &["H-9", "Propia", dia, "10", "X-1"],
        &["H-9", "Propia", dia, "10", "X-1"],
        // El mismo número, de otro ejercicio.
        &["H-9", "Propia", "2031-01-10", "10", "x-1"],
    ]);
    sin_el(&rows[1]);
    repetida(&rows[2], 3, "la serie, el número y el ejercicio");
    sin_el(&rows[3]);
    assert_eq!(ids, ["F-1", "X-1"]);
    let (rows, ids) = facturas(&[
        &["H-2", "Propia", dia, "1060", "X-1"],
        &["H-9", "Propia", dia, "10", "X-1"],
    ]);
    sin_el(&rows[1]);
    assert_eq!(ids, ["F-1", "X-1"]);
    let (rows, ids) = facturas(&[
        &["H-9", "Propia", dia, "10", "X-1"],
        &["H-2", "Propia", dia, "1060", "X-1"],
    ]);
    assert_eq!(avisos(&rows[1]), [otra_fila]);
    assert_eq!(ids, ["F-1", "X-1"]);
    // El que ya es de otra factura del CRM.
    let (rows, ids) = facturas(&[&["H-2", "Propia", dia, "1060", "F-1"]]);
    let ajeno = "El identificador externo de esta fila pertenece a otra factura y no se cambiará.";
    assert_eq!(avisos(&rows[0]), [ajeno]);
    assert_eq!(ids, ["F-1"]);
}
const REPETIDO: &str =
    "El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se guardará.";
/// Un catálogo vacío y un archivo de productos.
fn catalogo(filas: &[&[&'static str]], update: &[&str]) -> Caso {
    let columnas: &[&'static str] = &["referencia", "nombre", "precio", "id_externo"];
    Caso::new(Kind::Products, &[], &[&[columnas], filas].concat()).con(Action::Update, update)
}
fn productos(caso: &Caso) -> Vec<(String, String, i64, String)> {
    let lista: Vec<sales::Product> = records::list(&caso.db, sales::PRODUCTS).unwrap();
    let datos = |p: sales::Product| (p.reference, p.name, p.unit, p.ext);
    lista.into_iter().map(datos).collect()
}
#[test]
fn un_producto_distinto_con_el_identificador_de_otro_entra_sin_el() {
    let ana = Principal::owner("ana");
    let filas: &[&[&'static str]] = &[
        &["R-1", "Silla", "10", "X-1"],
        &["R-2", "Silla", "20", "X-1"],
        &["", "Mesa", "30", "x-1"],
        // Otra referencia es otro producto, aunque se llame igual que uno que no la tiene.
        &["R-3", "Mesa", "40", "X-1"],
        &["R-4", "Mesa", "50", "X-1"],
        // La referencia de otro con otro nombre: entra sin ella.
        &["R-1", "Otro nombre", "1", "X-1"],
        // El mismo: por la referencia o, si no la trae, porque no dice nada que no diga ya aquel.
        &["R-4", "Mesa", "1", "X-1"],
        &["", "Silla", "10", "X-1"],
        &["", "mesa", "30", "X-1"],
    ];
    let mut caso = catalogo(filas, &["name", "unit", "ext"]);
    let (a, rows) = caso.comprobar(&ana);
    for r in &rows[1..5] {
        assert_eq!((r.s, avisos(r)), (Outcome::New, vec![REPETIDO]));
    }
    let usada = "La referencia de esta fila ya la usa la fila 2 de este archivo y no se guardará.";
    assert_eq!(
        (rows[5].s, avisos(&rows[5])),
        (Outcome::New, vec![REPETIDO, usada])
    );
    for (r, fila) in rows[6..].iter().zip([6, 2, 4]) {
        let dup = r.dup.as_ref().unwrap();
        assert_eq!((r.s, dup.row), (Outcome::Duplicate, fila), "fila {}", r.n);
    }
    caso.guardar(&ana, &a).unwrap();
    let hay = |r: &str, n: &str, u: i64, e: &str| (r.into(), n.into(), u, e.into());
    let quedan = [
        hay("R-1", "Silla", 1_000, "X-1"),
        hay("R-2", "Silla", 2_000, ""),
        hay("", "Mesa", 3_000, ""),
        hay("R-3", "Mesa", 4_000, ""),
        hay("R-4", "Mesa", 5_000, ""),
        hay("", "Otro nombre", 100, ""),
    ];
    assert_eq!(productos(&caso), quedan);
    // Al volver a importarlo, cada fila es de su producto, no del que lleva el identificador.
    let otra_vez: &[&[&'static str]] = &[
        &["R-1", "Silla", "10", "X-1"],
        &["R-2", "Silla", "25", "X-1"],
        &["", "Mesa", "30", "X-1"],
        &["R-4", "Mesa", "55", "X-1"],
    ];
    let otro = catalogo(otra_vez, &[]);
    std::fs::copy(&otro.input.rows, &caso.input.rows).unwrap();
    let (a, rows) = caso.comprobar(&ana);
    let estados: Vec<Outcome> = rows.iter().map(|r| r.s).collect();
    let (igual, cambia) = (Outcome::Duplicate, Outcome::Updated);
    assert_eq!(estados, [igual, cambia, igual, cambia]);
    assert_eq!(rows[2].dup.as_ref().unwrap().by, "el nombre");
    caso.guardar(&ana, &a).unwrap();
    let mut quedan = quedan;
    (quedan[1].2, quedan[4].2) = (2_500, 5_500);
    assert_eq!(productos(&caso), quedan);
    // Si es igual en todo lo que trae, ni pidiéndolo se crea otro.
    caso.input.decisions.insert(4, Action::Create);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!((rows[2].s, a.counts.new), (igual, 0));
    // Un producto al que le cambian la referencia o el nombre sigue siendo el suyo.
    for (fila, queda) in [
        (&["R-9", "Silla", "10", "X-1"], ("R-9", "Silla")),
        (&["", "Taburete", "10", "X-1"], ("R-1", "Taburete")),
    ] {
        let caso = catalogo(&[&["R-1", "Silla", "10", "X-1"]], &["reference", "name"]);
        let (a, _) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        let otro = catalogo(&[fila], &[]);
        std::fs::copy(&otro.input.rows, &caso.input.rows).unwrap();
        let (a, _) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        assert_eq!(productos(&caso), [hay(queda.0, queda.1, 1_000, "X-1")]);
    }
}
#[test]
fn una_oportunidad_que_entro_sin_su_identificador_se_reconoce_por_el_nombre() {
    let ana = Principal::owner("ana");
    // Las de la ficha 1: «Web» lleva O-1 y «Tienda» entró sin él.
    let mut fichas = dos();
    fichas[0].deals.push(Deal {
        id: 2,
        name: "Tienda".into(),
        ..Default::default()
    });
    let columnas: &[&'static str] = &["nombre", "cliente", "id_externo", "importe"];
    let filas: &[&[&'static str]] = &[
        columnas,
        &["Web", "Propia", "O-1", "900"],
        &["Tienda", "Propia", "O-1", "250"],
    ];
    let campos = ["name", "amount", "ext"];
    let caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!(
        (rows[0].s, rows[1].s),
        (Outcome::Duplicate, Outcome::Updated)
    );
    let ajeno =
        "El identificador externo de esta fila pertenece a otra oportunidad y no se cambiará.";
    assert_eq!(avisos(&rows[1]), [ajeno]);
    caso.guardar(&ana, &a).unwrap();
    let ventas = |caso: &Caso| -> Vec<(String, i64, String)> {
        let ventas = caso.fichas().remove(0).deals.into_iter();
        ventas.map(|d| (d.name, d.amount, d.ext)).collect()
    };
    let web = ("Web".to_owned(), 90_000, "O-1".to_owned());
    assert_eq!(
        ventas(&caso),
        [web.clone(), ("Tienda".into(), 25_000, String::new())]
    );
    // Si el identificador es de una ficha que no ve, no se dice.
    let filas: &[&[&'static str]] = &[columnas, &["Tienda", "Propia", "O-2", "250"]];
    let caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    let (_, rows) = caso.comprobar(&comercial());
    let neutro = "El identificador externo de esta fila no se puede usar y no se cambiará.";
    assert_eq!(
        (rows[0].s, avisos(&rows[0])),
        (Outcome::Updated, vec![neutro])
    );
    // Con dos del mismo nombre, la del identificador.
    fichas[0].deals[1].name = "Web".into();
    let filas: &[&[&'static str]] = &[columnas, &["Web", "Propia", "O-1", "100"]];
    let caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(ventas(&caso)[0].1, 10_000);
}
#[test]
fn un_identificador_propio_manda_sobre_el_nombre_o_la_referencia_de_otro() {
    let ana = Principal::owner("ana");
    // Con los nombres cruzados, la que se llama como otra se decide, y al actualizar cambia la que lleva su
    // identificador.
    let mut fichas = dos();
    let venta = |id, name: &str, ext: &str| Deal {
        id,
        name: name.into(),
        ext: ext.into(),
        ..Default::default()
    };
    fichas[0].deals = vec![
        venta(1, "Renovación web", "100"),
        venta(2, "Renovación", "101"),
    ];
    let columnas: &[&'static str] = &["id_externo", "nombre", "cliente", "importe"];
    let filas: &[&[&'static str]] = &[
        columnas,
        &["100", "Renovación", "Propia", "555"],
        &["101", "Renovación", "Propia", "999"],
    ];
    let campos = ["amount", "ext"];
    let mut caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    let (_, rows) = caso.comprobar(&ana);
    por_decidir(&rows[0], "el nombre");
    assert_eq!(rows[1].s, Outcome::Updated);
    caso.input.decisions.insert(2, Action::Update);
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    let ventas = caso.fichas().remove(0).deals.into_iter();
    let quedan: Vec<_> = ventas.map(|d| (d.ext, d.amount)).collect();
    assert_eq!(quedan, [("100".into(), 55_500), ("101".into(), 99_900)]);
    // Sin ese identificador en el CRM, el nombre basta.
    let filas: &[&[&'static str]] = &[columnas, &["102", "Renovación", "Propia", "555"]];
    let caso = Caso::new(Kind::Deals, &fichas, filas);
    let dup = caso.comprobar(&ana).1.remove(0).dup.unwrap();
    assert_eq!(
        (dup.id.as_str(), dup.by.as_str()),
        ("1/2", "el cliente y el nombre")
    );

    // Productos, por la referencia o por el nombre.
    let ware = |id: u64, reference: &str, name: &str, unit: i64, ext: &str| serde_json::json!({"id": id, "name": name, "unit": unit, "rate": 21, "active": true, "reference": reference, "ext": ext});
    for (hay, filas, quedan) in [
        (
            [
                ware(1, "SIL-A", "Silla", 5_000, "1"),
                ware(2, "SIL-B", "Mesa", 20_000, "2"),
            ],
            [["SIL-B", "Silla", "55", "1"], ["SIL-C", "Mesa", "210", "2"]],
            [
                ("SIL-A", "Silla", 5_500, "1"),
                ("SIL-C", "Mesa", 21_000, "2"),
            ],
        ),
        (
            [
                ware(1, "", "Hora técnica", 5_000, "1"),
                ware(2, "", "Hora", 4_000, "2"),
            ],
            [["", "Hora", "55", "1"], ["", "Hora", "45", "2"]],
            [("", "Hora", 5_500, "1"), ("", "Hora", 4_500, "2")],
        ),
    ] {
        let campos = ["reference", "name", "unit", "ext"];
        let mut caso = catalogo(&[&filas[0], &filas[1]], &campos);
        for (id, producto) in (1..).zip(&hay) {
            caso.toca(sales::PRODUCTS, id, producto, |_| {});
        }
        // Sin referencia, el nombre es el de otro: se decide sobre el que lleva el identificador.
        let duda = if filas[0][0].is_empty() {
            Outcome::Undecided
        } else {
            Outcome::Updated
        };
        let (_, rows) = caso.comprobar(&ana);
        assert_eq!((rows[0].s, rows[1].s), (duda, Outcome::Updated));
        assert_eq!(rows[0].dup.as_ref().unwrap().id, "1");
        caso.input.decisions.insert(2, Action::Update);
        let (a, _) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        let quedan = quedan.map(|(r, n, u, e)| (r.into(), n.into(), u, e.into()));
        assert_eq!(productos(&caso), quedan);
    }
    // Con dos del mismo nombre, se compara con el que no tiene identificador, no con el de otro.
    let caso = catalogo(&[&["", "Hora", "55", "1"]], &["unit"]);
    for (id, ext) in [(1, "2"), (2, "")] {
        caso.toca(
            sales::PRODUCTS,
            id,
            &ware(id, "", "Hora", 4_000, ext),
            |_| {},
        );
    }
    let row = caso.comprobar(&ana).1.remove(0);
    assert_eq!(
        (row.s, row.dup.unwrap().id.as_str()),
        (Outcome::Undecided, "2")
    );
}
#[test]
fn un_codigo_que_el_archivo_repite_no_dice_de_quien_es_la_fila() {
    let ana = Principal::owner("ana");
    let ajena = |tipo: &str| {
        format!("El identificador externo de esta fila pertenece a otra {tipo} y no se guardará.")
    };
    let dia = "2030-01-10";
    // La factura H-1 está en el CRM con F-1. Da igual el orden, y que ella no venga.
    let columnas: &[&'static str] = &["id_externo", "numero", "cliente", "emision", "total"];
    let con = |acto, numeros: &[&'static str]| {
        let filas: Vec<[&'static str; 5]> = numeros
            .iter()
            .map(|n| ["F-1", n, "Propia", dia, "300"])
            .collect();
        let filas: Vec<&[&'static str]> = filas.iter().map(|f| &f[..]).collect();
        let caso = Caso::new(Kind::Invoices, &dos(), &[&[columnas], &filas[..]].concat());
        let caso = caso.con(acto, &["number", "total", "ext"]);
        caso.toca(records::PAST, 1, &sin_desglose(), |_| {});
        caso
    };
    for acto in [Action::Skip, Action::Fill, Action::Update] {
        for numeros in [&["H-1", "H-2", "H-3"][..], &["H-3", "H-1"], &["H-2", "H-3"]] {
            let caso = con(acto, numeros);
            let (a, rows) = caso.comprobar(&ana);
            for (r, numero) in rows.iter().zip(numeros) {
                if *numero == "H-1" {
                    assert_eq!(r.dup.as_ref().unwrap().id, "1");
                } else {
                    assert_eq!((r.s, avisos(r)[0]), (Outcome::New, &*ajena("factura")));
                }
            }
            caso.guardar(&ana, &a).unwrap();
            let quedan: Vec<Past> = records::list(&caso.db, records::PAST).unwrap();
            let total = if acto == Action::Update && numeros.contains(&"H-1") {
                30_000
            } else {
                50_000
            };
            assert_eq!((quedan[0].number.as_str(), quedan[0].total), ("H-1", total));
            assert!(
                quedan[1..]
                    .iter()
                    .all(|p| p.ext.is_empty() && p.number != "H-1")
            );
        }
    }
    // Excluir la suya no cambia a quién va la otra.
    let mut caso = con(Action::Update, &["H-1", "H-3"]);
    caso.input.excluded.insert(2);
    assert_eq!(caso.comprobar(&ana).1[1].s, Outcome::New);
    // Si no lo repite otra distinta, sigue diciendo cuál puede ser, pero con otro número se decide siempre: el de
    // una factura emitida no cambia.
    for (total, estado) in [(30_000, Outcome::Undecided), (50_000, Outcome::Undecided)] {
        let caso = con(Action::Update, &["H-3", "H-3"]);
        caso.toca(records::PAST, 1, &sin_desglose(), |p| {
            p["total"] = total.into()
        });
        let (_, rows) = caso.comprobar(&ana);
        assert_eq!(
            (rows[0].s, rows[0].dup.as_ref().unwrap().id.as_str()),
            (estado, "1")
        );
    }

    // Oportunidades: el mismo nombre, de otro cliente, también es otra.
    let columnas: &[&'static str] = &[
        "id_externo",
        "nombre",
        "cliente",
        "cliente_email",
        "importe",
    ];
    let filas: &[&[&'static str]] = &[
        columnas,
        &["O-1", "Tienda", "Secreta", "", "900"],
        &["O-1", "Web", "", "ficha1@example.org", "900"],
        &["O-1", "Web", "Propia", "", "900"],
        &["O-1", "App", "Propia", "", "100"],
    ];
    let caso = Caso::new(Kind::Deals, &dos(), filas).con(Action::Update, &["name", "amount"]);
    let (a, rows) = caso.comprobar(&ana);
    let estados: Vec<Outcome> = rows.iter().map(|r| r.s).collect();
    let (nueva, igual) = (Outcome::New, Outcome::Duplicate);
    assert_eq!(estados, [nueva, igual, igual, nueva]);
    assert_eq!(avisos(&rows[0]), [ajena("oportunidad")]);
    caso.guardar(&ana, &a).unwrap();
    let fichas = caso.fichas();
    let ventas = |i: usize| -> Vec<&str> { fichas[i].deals.iter().map(|d| &*d.name).collect() };
    assert_eq!(
        (ventas(0), ventas(1)),
        (vec!["Web", "App"], vec!["Web", "Tienda"])
    );
    // De una ficha que la persona no ve, no se dice de quién es.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["O-2", "Tienda", "Propia", "", "900"],
        &["O-2", "App", "Propia", "", "900"],
    ];
    let (_, rows) = Caso::new(Kind::Deals, &dos(), filas).comprobar(&comercial());
    let neutro = "El identificador externo de esta fila no se puede usar y no se guardará.";
    for r in &rows {
        assert_eq!((r.s, avisos(r)), (Outcome::New, vec![neutro]));
    }

    // Productos: los nuevos entran, y el que ya está no cambia de referencia.
    let silla = serde_json::json!({"id": 1, "name": "Silla", "unit": 1_000, "rate": 21, "active": true, "reference": "R-1", "ext": "X-1"});
    for filas in [
        &[
            &["R-3", "Banco", "30", "X-1"][..],
            &["R-1", "Silla", "10", "X-1"],
        ][..],
        &[&["R-3", "Banco", "30", "X-1"], &["", "Mesa", "10", "X-1"]],
    ] {
        let caso = catalogo(filas, &["reference", "name", "unit"]);
        caso.toca(sales::PRODUCTS, 1, &silla, |_| {});
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!(rows[0].s, Outcome::New);
        caso.guardar(&ana, &a).unwrap();
        let quedan = productos(&caso);
        assert_eq!(
            quedan[0],
            ("R-1".into(), "Silla".into(), 1_000, "X-1".into())
        );
        assert_eq!(
            quedan[1],
            ("R-3".into(), "Banco".into(), 3_000, String::new())
        );
    }
}
/// La fila solo coincide en el identificador externo: hay que decidir, y se dice en qué no coincide.
fn por_decidir(r: &Review, but: &str) {
    let dup = r.dup.as_ref().unwrap();
    assert_eq!((r.s, dup.weak), (Outcome::Undecided, true), "fila {}", r.n);
    assert_eq!(dup.by, "el identificador externo");
    assert_eq!(dup.but, but);
}
const LAS_CUATRO: [Action; 4] = [Action::Create, Action::Fill, Action::Update, Action::Skip];
#[test]
fn el_identificador_de_otra_factura_no_basta_para_decir_que_es_ella() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &["id_externo", "numero", "cliente", "emision", "base"];
    let con = |fila: &[&'static str]| {
        let caso = Caso::new(Kind::Invoices, &dos(), &[columnas, fila]);
        let caso = caso.con(Action::Update, &["number", "name", "date", "base", "total"]);
        caso.toca(records::PAST, 1, &factura(), |_| {});
        caso
    };
    let facturas = |caso: &Caso| -> Vec<(String, i64, String)> {
        let lista: Vec<Past> = records::list(&caso.db, records::PAST).unwrap();
        let datos = |p: Past| (p.number, p.total, p.ext);
        lista.into_iter().map(datos).collect()
    };
    let hay = |n: &str, t: i64, e: &str| (n.to_owned(), t, e.to_owned());
    let nueva: &[&'static str] = &["F-1", "4", "Secreta", "2030-02-10", "300"];
    let mut caso = con(nueva);
    for dup in [Action::Skip, Action::Fill, Action::Update] {
        caso.input.policy.dup = dup;
        let (a, rows) = caso.comprobar(&ana);
        let but = "el número, en el cliente, en la fecha ni en los importes";
        por_decidir(&rows[0], but);
        assert_eq!(rows[0].can, LAS_CUATRO);
        assert!(!a.counts.importable() && caso.plan().is_empty());
    }
    // Aparte entra sin él, y el total que falta no se calcula con el IVA de la otra. Fila a fila o para todas.
    let ajena = "El identificador externo de esta fila pertenece a otra factura y no se guardará.";
    for general in [false, true] {
        let mut caso = con(nueva);
        if general {
            caso.input.policy.weak = Action::Create;
        } else {
            caso.input.decisions.insert(2, Action::Create);
        }
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!((rows[0].s, rows[0].can.len()), (Outcome::New, 4));
        assert!(avisos(&rows[0]).contains(&ajena));
        caso.guardar(&ana, &a).unwrap();
        let quedan = [hay("H-1", 106_000, "F-1"), hay("4", 30_000, "")];
        assert_eq!(facturas(&caso), quedan);
        // Al volver a importarla, es la suya.
        let (_, rows) = caso.comprobar(&ana);
        let dup = rows[0].dup.as_ref().unwrap();
        assert_eq!((dup.id.as_str(), dup.weak), ("2", false));
    }
    let mut caso = con(nueva);
    caso.input.decisions.insert(2, Action::Update);
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(facturas(&caso).len(), 1);
    assert_eq!(facturas(&caso)[0].0, "4");
    // Sin campos que actualizar no cambia nada, y se dice.
    caso.input.policy.update.clear();
    caso.toca(records::PAST, 1, &factura(), |p| {
        *p = serde_json::to_value(factura()).unwrap()
    });
    let row = caso.comprobar(&ana).1.remove(0);
    assert_eq!(row.s, Outcome::Duplicate);
    let nada = |a: &&str| a.starts_with("No se cambiará nada: marca en «Campos");
    assert!(avisos(&row).iter().any(nada));

    // Con otro número o de otra serie se decide, aunque sea del mismo cliente, el mismo día y por lo mismo: puede ser
    // otra. Con otra fecha y todo lo demás igual, es ella.
    let columnas: &[&'static str] = &[
        "id_externo",
        "serie",
        "numero",
        "cliente",
        "emision",
        "total",
    ];
    let dia = "2030-01-10";
    for (fila, but) in [
        (["F-1", "", "H-7", "Propia", dia, "1060"], Some("el número")),
        (["F-1", "B", "H-1", "Propia", dia, "1060"], Some("la serie")),
        (
            ["F-1", "B", "H-1", "Propia", dia, "90"],
            Some("la serie ni en el total"),
        ),
        (["F-1", "", "H-1", "Propia", "2031-01-10", "1060"], None),
        (
            ["F-1", "", "H-7", "Nadie", dia, "1060"],
            Some("el número ni en el cliente"),
        ),
    ] {
        let mut caso = Caso::new(Kind::Invoices, &dos(), &[columnas, &fila]);
        caso.toca(records::PAST, 1, &factura(), |_| {});
        let row = caso.comprobar(&ana).1.remove(0);
        match but {
            Some(but) => por_decidir(&row, but),
            None => assert_eq!((row.s, row.dup.unwrap().weak), (Outcome::Duplicate, false)),
        }
        // Con la casilla, basta el identificador.
        caso.input.policy.own_ids = true;
        let row = caso.comprobar(&ana).1.remove(0);
        assert_eq!((row.s, row.dup.unwrap().weak), (Outcome::Duplicate, false));
    }
    // A quien no ve los importes no se le dice si el total es el mismo.
    let todo = perms::ALL;
    let ciega = persona("eva", &[(A::Ver, todo), (A::Importar, todo)], &[]);
    for total in ["1060", "90"] {
        let filas: &[&[&'static str]] = &[columnas, &["F-1", "", "H-7", "Propia", dia, total]];
        let caso = Caso::new(Kind::Invoices, &dos(), filas);
        caso.toca(records::PAST, 1, &factura(), |_| {});
        por_decidir(&caso.comprobar(&ciega).1[0], "el número");
    }
    // La que ya está registrada con ese número, o en otra fila, es la que hay que mirar.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["F-1", "", "4", "Secreta", dia, "300"],
        &["F-1", "", "4", "Secreta", dia, "300"],
    ];
    let mut caso = Caso::new(Kind::Invoices, &dos(), filas);
    caso.toca(records::PAST, 1, &factura(), |_| {});
    caso.input.decisions.insert(2, Action::Create);
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!((rows[0].s, rows[1].s), (Outcome::New, Outcome::Duplicate));
    assert_eq!(rows[1].dup.as_ref().unwrap().row, 2);
}
#[test]
fn el_identificador_de_la_oportunidad_de_otro_cliente_no_basta() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &["id_externo", "nombre", "cliente", "importe"];
    let con = |fila: &[&'static str]| {
        Caso::new(Kind::Deals, &dos(), &[columnas, fila]).con(Action::Update, &["name", "amount"])
    };
    for (nombre, but) in [
        ("Tienda", "el cliente, en el nombre ni en el importe"),
        ("Web", "el cliente ni en el importe"),
    ] {
        let mut fichas = dos();
        fichas[1].deals.clear();
        let filas: &[&[&'static str]] = &[columnas, &["O-1", nombre, "Secreta", "300"]];
        let mut caso = Caso::new(Kind::Deals, &fichas, filas);
        let row = caso.comprobar(&ana).1.remove(0);
        por_decidir(&row, but);
        assert_eq!(row.can, LAS_CUATRO);
        assert_eq!(row.dup.unwrap().label, "Web · Propia");
        caso.input.policy.weak = Action::Create;
        let (a, rows) = caso.comprobar(&ana);
        let ajena =
            "El identificador externo de esta fila pertenece a otra oportunidad y no se guardará.";
        assert_eq!((rows[0].s, avisos(&rows[0])), (Outcome::New, vec![ajena]));
        caso.guardar(&ana, &a).unwrap();
        let fichas = caso.fichas();
        assert!(fichas[0].deals == dos()[0].deals);
        assert_eq!(
            (&*fichas[1].deals[0].name, &*fichas[1].deals[0].ext),
            (nombre, "")
        );
    }
    // Del mismo cliente, con otro nombre y otro importe, puede ser otra suya con el código del cliente.
    let (_, rows) = con(&["O-1", "Tienda", "Propia", "300"]).comprobar(&ana);
    por_decidir(&rows[0], "el nombre ni en el importe");
    assert_eq!(rows[0].dup.as_ref().unwrap().also, "el cliente");
    // Lo tenga o no su ficha.
    let mut fichas = dos();
    fichas[0].deals[0].ext = "E-1".into();
    let filas: &[&[&'static str]] = &[columnas, &["E-1", "Tienda", "Propia", "300"]];
    let (_, rows) = Caso::new(Kind::Deals, &fichas, filas).comprobar(&ana);
    por_decidir(&rows[0], "el nombre ni en el importe");
    // Si ese cliente ya tiene otra con ese nombre y su propio identificador, tampoco se toca sin decidir.
    let mut caso = con(&["O-1", "Web", "Secreta", "300"]);
    let row = caso.comprobar(&ana).1.remove(0);
    por_decidir(&row, "el cliente ni en el importe");
    assert_eq!(row.dup.as_ref().unwrap().id, "1/1");
    // También puede ser otra más de ese cliente.
    assert_eq!(row.can, LAS_CUATRO);
    assert!(avisos(&row)[0].starts_with("Su cliente ya tiene otra oportunidad con este nombre"));
    // La que entró sin él porque era de otra es la suya.
    let mut fichas = dos();
    fichas[1].deals[0].ext.clear();
    // Con otro importe se decide, y es con ella.
    for (importe, estado) in [("900", Outcome::Duplicate), ("300", Outcome::Undecided)] {
        let filas: &[&[&'static str]] = &[columnas, &["O-1", "Web", "Secreta", importe]];
        let (_, rows) = Caso::new(Kind::Deals, &fichas, filas).comprobar(&ana);
        let dup = rows[0].dup.as_ref().unwrap();
        assert_eq!((rows[0].s, dup.id.as_str()), (estado, "2/1"));
    }
    // La casilla no resuelve que el cliente y el nombre sean de otra, y no se aconseja. Sin esa otra, sí.
    assert!(!row.dup.unwrap().settles);
    caso.input.policy.own_ids = true;
    assert_eq!(caso.comprobar(&ana).1[0].s, Outcome::Undecided);
    let mut caso = con(&["O-1", "App", "Secreta", "300"]);
    assert!(caso.comprobar(&ana).1.remove(0).dup.unwrap().settles);
    caso.input.policy.own_ids = true;
    let row = caso.comprobar(&ana).1.remove(0);
    assert_eq!((row.s, &*row.dup.unwrap().id), (Outcome::Updated, "1/1"));
    // Si no puede cambiar la ficha de la otra, no se comparan.
    let quien = luis(&[
        (M::Contactos, &[A::Ver], perms::ALL),
        (M::Oportunidades, &[A::Ver], perms::ALL),
        (M::Oportunidades, &[A::Importar], perms::OWN),
    ]);
    let (_, rows) = con(&["O-2", "Tienda", "Propia", "300"]).comprobar(&quien);
    por_decidir(&rows[0], "el cliente ni en el nombre");
    let dup = rows[0].dup.as_ref().unwrap();
    assert_eq!(rows[0].can, [Action::Create, Action::Skip]);
    assert!(dup.label == "otra oportunidad del CRM" && dup.diffs.is_empty());
}
#[test]
fn el_identificador_de_otro_producto_no_basta() {
    let ana = Principal::owner("ana");
    let silla = |reference: &str| serde_json::json!({"id": 1, "name": "Silla", "unit": 1_000, "rate": 21, "active": true, "reference": reference, "ext": "X-1"});
    let con = |referencia: &str, fila: &[&'static str]| {
        let caso = catalogo(&[fila], &["reference", "name", "unit"]);
        caso.toca(sales::PRODUCTS, 1, &silla(referencia), |_| {});
        caso
    };
    let mut caso = con("R-1", &["R-2", "Mesa", "20", "X-1"]);
    let row = caso.comprobar(&ana).1.remove(0);
    por_decidir(&row, "la referencia, en el nombre ni en el precio");
    assert!(row.can == LAS_CUATRO && row.issues.is_empty());
    caso.input.policy.weak = Action::Create;
    let (a, rows) = caso.comprobar(&ana);
    let ajeno = "El identificador externo de esta fila pertenece a otro producto y no se guardará.";
    assert_eq!((rows[0].s, avisos(&rows[0])), (Outcome::New, vec![ajeno]));
    caso.guardar(&ana, &a).unwrap();
    let hay = |r: &str, n: &str, u: i64, e: &str| (r.into(), n.into(), u, e.into());
    let quedan = [
        hay("R-1", "Silla", 1_000, "X-1"),
        hay("R-2", "Mesa", 2_000, ""),
    ];
    assert_eq!(productos(&caso), quedan);
    // Es el mismo si se llama igual o tiene su referencia. Con otro nombre, y sin referencia en uno de los dos, si
    // vale lo mismo.
    let (sin, si) = ("el nombre ni en el precio", "");
    for (referencia, fila, but) in [
        ("R-1", ["R-2", "Silla", "20", "X-1"], si),
        ("R-1", ["R-1", "Mesa", "20", "X-1"], si),
        ("R-1", ["", "Mesa", "10", "X-1"], si),
        ("", ["R-2", "Mesa", "10", "X-1"], si),
        ("", ["", "Mesa", "10", "X-1"], si),
        ("R-1", ["", "Mesa", "20", "X-1"], sin),
        ("", ["R-2", "Mesa", "20", "X-1"], sin),
        ("", ["", "Mesa", "20", "X-1"], sin),
        (
            "R-1",
            ["R-2", "Mesa", "10", "X-1"],
            "la referencia ni en el nombre",
        ),
    ] {
        let row = con(referencia, &fila).comprobar(&ana).1.remove(0);
        match but {
            "" => assert_eq!(row.s, Outcome::Updated, "{fila:?}"),
            but => por_decidir(&row, but),
        }
    }
}
#[test]
fn el_identificador_de_la_ficha_de_otra_persona_no_basta() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &[
        "id_externo",
        "nombre",
        "empresa",
        "email",
        "telefono",
        "nif",
    ];
    // La ficha 1 es de Ana Ruiz, de Acme.
    let mut fichas = dos();
    (fichas[0].name, fichas[0].company) = ("Ana Ruiz".into(), "Acme S.L.".into());
    let con = |filas: &[&[&'static str]]| {
        let caso = Caso::new(Kind::Clients, &fichas, &[&[columnas], filas].concat());
        caso.con(Action::Update, &["name", "phone", "ext"])
    };
    // Una compañera con el código de la empresa.
    let berta: &[&'static str] = &[
        "E-1",
        "Berta Mas",
        "Acme",
        "b@example.org",
        "600000009",
        NIF[2],
    ];
    let but = "el nombre, en el correo, en el teléfono ni en el NIF";
    let mut caso = con(&[berta]);
    let row = caso.comprobar(&ana).1.remove(0);
    por_decidir(&row, but);
    assert_eq!(row.can, LAS_CUATRO);
    caso.input.policy.weak = Action::Create;
    let (a, rows) = caso.comprobar(&ana);
    let ajena = "El identificador externo de esta fila pertenece a otra ficha y no se guardará.";
    assert_eq!((rows[0].s, avisos(&rows[0])), (Outcome::New, vec![ajena]));
    caso.guardar(&ana, &a).unwrap();
    let hay: Vec<_> = caso
        .fichas()
        .into_iter()
        .map(|c| (c.name, c.profile.ext))
        .collect();
    assert_eq!(hay[0], ("Ana Ruiz".into(), "E-1".into()));
    assert_eq!(hay[2], ("Berta Mas".into(), String::new()));
    // Al volver a importarla es la suya, por su correo, y el código no lo contradice.
    let (_, rows) = caso.comprobar(&ana);
    let dup = rows[0].dup.as_ref().unwrap();
    assert_eq!(
        (dup.id.as_str(), dup.by.as_str()),
        ("3", "el correo electrónico")
    );
    // Con el nombre corregido, u otro dato que lo confirme, es ella.
    for fila in [
        ["E-1", "Ruiz, Ana", "", "b@example.org", "", ""],
        ["E-1", "Ana Ruiz", "", "b@example.org", "600000009", NIF[2]],
        ["E-1", "Ana Ruiz Pérez", "", "", "600000001", ""],
        ["E-1", "Anna Ruiz", "", "", "", ""],
        ["E-1", "Anna Ruiz", "", "b@example.org", "", NIF[0]],
        ["E-1", "Berta Mas", "", "ficha1@example.org", "", ""],
        ["E-1", "Berta Mas", "", "", "600 000 001", ""],
        ["E-1", "Berta Mas", "", "", "", NIF[0]],
        // Sin nombre de persona, por la empresa.
        ["E-1", "", "ACME", "b@example.org", "", ""],
    ] {
        let (_, rows) = con(&[&fila]).comprobar(&ana);
        let dup = rows[0].dup.as_ref().unwrap();
        assert_eq!((dup.id.as_str(), dup.weak), ("1", false), "{fila:?}");
    }
    for nombre in ["Berta Mas", "Ana Rius Mas", "Ana"].map(|n| ["E-1", n, "Acme", "", "", ""]) {
        let row = con(&[&nombre]).comprobar(&ana).1.remove(0);
        assert_eq!(row.dup.unwrap().weak, nombre[1] != "Ana", "{nombre:?}");
    }
    assert!(!super::clients::alike("Cliente 1", "Cliente 2"));
    assert!(!super::clients::alike("Cliente 1", "Cliente 12"));
    // Quien no ve los NIF no sabe si es el mismo. Quien no puede cambiar la ficha, la crea aparte o la omite.
    let ciega = sin_ver(&[Field::Fiscal]);
    let fila: &[&'static str] = &["E-1", "Berta Mas", "", "b@example.org", "", NIF[2]];
    let row = con(&[fila]).comprobar(&ciega).1.remove(0);
    por_decidir(&row, "el nombre ni en el correo");
    let marta = Principal::role("marta", "marketing");
    let fila: &[&'static str] = &["E-1", "Berta Mas", "", "b@example.org", "", ""];
    let row = con(&[fila]).comprobar(&marta).1.remove(0);
    por_decidir(&row, "el nombre ni en el correo");
    assert_eq!(row.can, [Action::Create, Action::Skip]);
    assert_eq!(row.dup.unwrap().label, "otra ficha del CRM");
    // Dentro del archivo, la repetida se omite. Si el mismo código lo lleva además otra persona, no es de nadie:
    // entran todas, y se avisa.
    let filas: &[&[&'static str]] = &[
        &["Z", "Carla Gil", "Zeta", "c@example.org", "600000007", ""],
        &["Z", "Carla Gil Mir", "Zeta", "", "", ""],
        &["Z", "Diana Pons", "Zeta", "d@example.org", "600000008", ""],
        &["Z", "Carla G.", "Zeta", "", "600 000 007", ""],
    ];
    let (nueva, igual) = (Outcome::New, Outcome::Duplicate);
    let carla = [filas[0], filas[1], filas[3]];
    let (_, rows) = con(&carla).comprobar(&ana);
    let estados: Vec<Outcome> = rows.iter().map(|r| r.s).collect();
    assert_eq!(estados, [nueva, igual, igual]);
    let caso = con(filas);
    let (a, rows) = caso.comprobar(&ana);
    assert!(rows.iter().all(|r| r.s == nueva));
    assert_eq!(avisos(&rows[2]), [REPETIDO]);
    caso.guardar(&ana, &a).unwrap();
    let ids: Vec<String> = caso.fichas().into_iter().map(|c| c.profile.ext).collect();
    assert_eq!(ids, ["E-1", "E-2", "Z", "", "", ""]);
}
#[test]
fn dos_proyectos_con_el_mismo_identificador_entran_los_dos() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &["id_externo", "proyecto", "cliente", "tarea"];
    let filas: &[&[&'static str]] = &[
        columnas,
        &["P-1", "Obra", "Propia", "a"],
        &["P-1", "", "Propia", "b"],
        &["P-1", "Reforma", "Propia", "c"],
        &["p-1", "obra", "propia", "d"],
        &["P-1", "", "Propia", "e"],
        &["P-1", "Obra", "Secreta", "f"],
        &["P-2", "", "Propia", "g"],
        &["", "", "Propia", "h"],
    ];
    let caso = Caso::new(Kind::Projects, &dos(), filas);
    let (a, rows) = caso.comprobar(&ana);
    let (nuevo, mal) = (Outcome::New, Outcome::Failed);
    let estados: Vec<Outcome> = rows.iter().map(|r| r.s).collect();
    assert_eq!(
        estados,
        [nuevo, nuevo, nuevo, nuevo, nuevo, nuevo, mal, mal]
    );
    let sigue = |fila: u32| format!("Se añade al proyecto de la fila {fila}.");
    for (i, aviso) in [
        (1, sigue(2)),
        (2, REPETIDO.into()),
        (3, sigue(2)),
        // La última que trae el nombre es la de Obra.
        (4, sigue(2)),
        (5, REPETIDO.into()),
        (6, "Falta el nombre del proyecto.".into()),
        (7, "Falta el nombre del proyecto.".into()),
    ] {
        assert_eq!(avisos(&rows[i]), [aviso], "fila {}", i + 2);
    }
    assert_eq!(
        (rows[1].label.as_str(), rows[4].label.as_str()),
        ("Obra", "Obra")
    );
    assert_eq!(a.counts.records_new, 3);
    let hay = |t: &str, e: &str, x: &str| (t.to_owned(), e.to_owned(), x.to_owned());
    assert_eq!(
        obras(&caso),
        [
            hay("Obra", "P-1", "abde"),
            hay("Reforma", "", "c"),
            hay("Obra", "", "f")
        ]
    );

    // Con el de uno que ya está en el CRM y otro nombre, se decide. Sin nombre, es de aquel.
    let obra = [proyecto("Obra", 1, "P-1")];
    let ajeno = "El identificador externo de esta fila pertenece a otro proyecto y no se guardará.";
    for (fila, but) in [
        (["P-1", "Reforma", "Propia", "c"], "el nombre"),
        (["P-1", "Obra", "Secreta", "f"], "el cliente"),
    ] {
        let mut caso = con_proyectos(&obra, &[columnas, &fila]);
        let row = caso.comprobar(&ana).1.remove(0);
        por_decidir(&row, but);
        assert_eq!(row.can, [Action::Create, Action::Skip]);
        caso.input.decisions.insert(2, Action::Create);
        let row = caso.comprobar(&ana).1.remove(0);
        assert_eq!((row.s, avisos(&row)), (nuevo, vec![ajeno]));
    }
    // Si el archivo lo repite en proyectos distintos, no dice de cuál es la fila: los nuevos entran sin él.
    let (_, rows) = con_proyectos(&obra, filas).comprobar(&ana);
    for i in [0, 1, 3, 4] {
        assert_eq!((rows[i].s, rows[i].can.len()), (Outcome::Duplicate, 1));
        assert_eq!(rows[i].dup.as_ref().unwrap().label, "Obra");
    }
    for i in [2, 5] {
        assert_eq!((rows[i].s, avisos(&rows[i])), (nuevo, vec![ajeno]));
    }
}
/// Un proyecto del tablero, tal como se guarda.
fn proyecto(title: &str, client: u64, ext: &str) -> serde_json::Value {
    let sheet = kanban::Sheet {
        title: title.into(),
        client,
        ext: ext.into(),
        ..Default::default()
    };
    serde_json::to_value(kanban::Project::imported(sheet, String::new())).unwrap()
}
fn con_proyectos(hay: &[serde_json::Value], filas: &[&[&'static str]]) -> Caso {
    let caso = Caso::new(Kind::Projects, &dos(), filas);
    caso.ajusta(|s| {
        for (i, p) in hay.iter().enumerate() {
            s["projects"][format!("K-{i:02}")] = p.clone()
        }
    });
    caso
}
/// Los proyectos que se crearían, con sus tareas juntas.
fn obras(caso: &Caso) -> Vec<(String, String, String)> {
    let plan = caso.plan().into_iter().map(|op| {
        let Op::Project { sheet, .. } = op else {
            panic!("solo proyectos")
        };
        let tareas: String = sheet.tasks.into_iter().map(|t| t.0).collect();
        (sheet.title, sheet.ext, tareas)
    });
    plan.collect()
}
#[test]
fn las_filas_sin_nombre_corren_la_suerte_de_su_proyecto() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &["id_externo", "proyecto", "cliente", "tarea", "vencimiento"];
    let obra = |e: &str, t: &str| ("Obra".to_owned(), e.to_owned(), t.to_owned());
    let falta = |ends: &str| {
        format!(
            "Falta el nombre del proyecto. Por el identificador externo es el de la fila 3, que {ends}."
        )
    };
    // La que trae el nombre tiene un error: las suyas también, y no acaban en el proyecto anterior.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["P-1", "Obra", "Propia", "a", ""],
        &["P-1", "Reforma", "Propia", "b", "99/99/2026"],
        &["P-1", "", "Propia", "c", ""],
        &["P-1", "", "Propia", "d", ""],
        // Las de otro cliente no son de ninguno.
        &["P-1", "", "Secreta", "e", ""],
    ];
    let mut caso = Caso::new(Kind::Projects, &dos(), filas);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!((a.counts.new, a.counts.errors), (1, 4));
    for r in &rows[2..4] {
        assert_eq!(avisos(r), [falta("tiene errores")]);
    }
    assert_eq!(avisos(&rows[4]), ["Falta el nombre del proyecto."]);
    assert_eq!(obras(&caso), [obra("P-1", "a")]);
    // Lo mismo si se excluye.
    caso.input.excluded.insert(3);
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!(avisos(&rows[2]), [falta("has excluido")]);
    assert_eq!(obras(&caso), [obra("P-1", "a")]);
    // La excluida de un proyecto que sigue entrando no lo cambia.
    caso.input.excluded = [2].into();
    caso.input
        .fixes
        .insert((3, "vencimiento".into()), String::new());
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!((rows[2].s, &*rows[2].label), (Outcome::New, "Reforma"));

    // Si el suyo ya está en el CRM, se omiten con él. Por decidir: se hace con ellas lo que con la suya.
    let columnas = &columnas[..4];
    let filas: &[&[&'static str]] = &[
        columnas,
        &["P-1", "Obra", "Propia", "a"],
        &["P-1", "Reforma", "Propia", "b"],
        &["P-1", "", "Propia", "c"],
        &["P-9", "Jardín", "Secreta", "d"],
        &["P-9", "", "Secreta", "e"],
    ];
    let hay = [proyecto("Reforma", 1, ""), proyecto("Garaje", 1, "P-9")];
    let mut caso = con_proyectos(&hay, filas);
    let (a, rows) = caso.comprobar(&ana);
    let estados: Vec<Outcome> = rows.iter().map(|r| r.s).collect();
    let duda = Outcome::Undecided;
    let igual = Outcome::Duplicate;
    assert_eq!(estados, [Outcome::New, igual, igual, duda, duda]);
    assert_eq!(a.counts.review, 2);
    let sigue = "Es del proyecto de la fila 5, que está por decidir: con esta se hará lo que elijas en aquella.";
    assert_eq!(avisos(&rows[4]), [sigue]);
    assert!(rows[4].can.is_empty() && rows[4].dup.is_none());
    assert_eq!(obras(&caso), [obra("P-1", "a")]);
    // Ni pidiéndolo se crea otra vez el que ya está.
    caso.input.decisions = [(3, Action::Create), (5, Action::Create)].into();
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!((rows[1].s, rows[2].s), (igual, igual));
    assert_eq!(
        avisos(&rows[2]),
        ["Es del proyecto de la fila 3, que no se importa."]
    );
    assert_eq!(rows[4].s, Outcome::New);
    let jardin = ("Jardín".into(), String::new(), "de".into());
    assert_eq!(obras(&caso), [obra("P-1", "a"), jardin]);
    // Sola, es del proyecto con su código y su cliente, no del de otro.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["P-9", "", "Secreta", "a"],
        &["P-9", "", "Propia", "b"],
        &["P-9", "", "", "c"],
    ];
    let (_, rows) = con_proyectos(&hay, filas).comprobar(&ana);
    assert_eq!(avisos(&rows[0]), ["Falta el nombre del proyecto."]);
    for r in &rows[1..] {
        assert_eq!(r.dup.as_ref().unwrap().label, "Garaje");
    }
}
#[test]
fn un_listado_de_proyectos_con_el_codigo_repetido_se_vuelve_a_importar_sin_preguntar() {
    // El primero se quedó el código, y los demás entraron sin él.
    let ana = Principal::owner("ana");
    let hay = [
        proyecto("Cocina", 1, "OB"),
        proyecto("Baño", 2, ""),
        proyecto("Garaje", 0, ""),
    ];
    let filas: &[&[&'static str]] = &[
        &["id_externo", "proyecto", "cliente"],
        &["OB", "Cocina", "Propia"],
        &["OB", "Baño", "Secreta"],
        &["OB", "Garaje", ""],
        &["OB", "Terraza", "Secreta"],
    ];
    let (_, rows) = con_proyectos(&hay, filas).comprobar(&ana);
    let datos: Vec<_> = rows
        .iter()
        .map(|r| (r.s, r.dup.as_ref().map_or("", |d| d.by.as_str())))
        .collect();
    let (igual, titulo) = (Outcome::Duplicate, "el nombre y el cliente");
    assert_eq!(
        datos,
        [
            (igual, "el identificador externo"),
            (igual, titulo),
            (igual, titulo),
            (Outcome::New, "")
        ]
    );
    // También si solo viene uno, sin código en la fila o con el de nadie. Y no se crea aunque se pida.
    for ext in ["OB", "", "ZZ"] {
        let filas: &[&[&'static str]] = &[filas[0], &[ext, "Baño", "Secreta"]];
        let mut caso = con_proyectos(&hay, filas);
        caso.input.policy.weak = Action::Create;
        caso.input.decisions.insert(2, Action::Create);
        let row = caso.comprobar(&ana).1.remove(0);
        assert_eq!((row.s, &row.can[..]), (igual, &[Action::Skip][..]), "{ext}");
    }
}
#[test]
fn el_dato_de_una_ficha_con_su_propio_identificador_no_dice_que_la_fila_sea_suya() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &[
        "id_externo",
        "nombre",
        "empresa",
        "email",
        "telefono",
        "nif",
    ];
    const CIF: &str = "B10000370";
    // Dos personas de la misma empresa, cada una con su código. Solo la primera tiene el NIF.
    let mut fichas = dos();
    for (c, name, tax) in [(0, "Jordi Vila", CIF), (1, "Ana Gil", "")] {
        (fichas[c].name, fichas[c].company) = (name.into(), "Talleres Vila S.L.".into());
        fichas[c].profile.tax = tax.into();
    }
    let con = |fichas: &[Contact], filas: &[&[&'static str]]| {
        let caso = Caso::new(Kind::Clients, fichas, &[&[columnas], filas].concat());
        caso.con(Action::Update, &["name", "email", "phone", "tax"])
    };
    let laura = |mail, phone, tax| ["E-2", "Laura Mas", "Talleres Vila", mail, phone, tax];
    // Por el NIF, que es el de la empresa, o por la centralita, la fila sigue siendo de quien lleva el código.
    for fila in [
        laura("l@example.org", "600000009", CIF),
        laura("l@example.org", "600000001", ""),
    ] {
        let (a, rows) = con(&fichas, &[&fila]).comprobar(&ana);
        assert_eq!(
            (rows[0].s, &*rows[0].dup.as_ref().unwrap().id),
            (Outcome::Undecided, "2")
        );
        assert!(!a.counts.importable());
    }
    // También si la de la otra viene antes en el archivo.
    let filas: &[&[&'static str]] = &[
        &["E-1", "Jordi Vila", "Talleres Vila", "", "600000005", CIF],
        &laura("l@example.org", "600000009", CIF),
    ];
    let (_, rows) = con(&fichas, filas).comprobar(&ana);
    assert_eq!(
        (rows[0].s, rows[1].s),
        (Outcome::Updated, Outcome::Undecided)
    );
    assert_eq!(rows[1].dup.as_ref().unwrap().id, "2");
    // El correo es de una sola: son dos fichas distintas y no se puede saber.
    let caso = con(&fichas, &[&laura("ficha1@example.org", "600000009", "")]);
    let row = caso.comprobar(&ana).1.remove(0);
    let can = vec![Action::Create, Action::Skip];
    assert_eq!((row.s, row.can), (Outcome::Undecided, can));
    assert!(row.issues[0].m.contains("coincide con fichas distintas: Ana Gil · Talleres Vila S.L. (por el identificador externo) y Jordi Vila"));
    // La que entró sin código porque era de otra se reconoce por su correo, si se llama igual o parecido. El NIF es el
    // de la empresa: solo, si se llama igual.
    let mut bare = fichas.clone();
    bare[0].profile.ext.clear();
    for (nombre, mail, tax, estado) in [
        ("Jordi Vila", "ficha1@example.org", "", Outcome::Duplicate),
        ("Jordi Vila", "", CIF, Outcome::Duplicate),
        ("Jordi Vila Pons", "", CIF, Outcome::Undecided),
        ("Laura Mas", "ficha1@example.org", "", Outcome::Undecided),
        ("Laura Mas", "", CIF, Outcome::Undecided),
    ] {
        let (_, rows) = con(&bare, &[&["E-2", nombre, "", mail, "", tax]]).comprobar(&ana);
        assert_eq!(rows[0].s, estado, "{nombre} {mail} {tax}");
        if nombre != "Laura Mas" {
            assert_eq!(rows[0].dup.as_ref().unwrap().id, "1");
        }
    }
}
#[test]
fn un_nombre_parecido_o_la_centralita_no_bastan_si_lo_demas_es_de_otra_persona() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &[
        "id_externo",
        "nombre",
        "empresa",
        "email",
        "telefono",
        "nif",
    ];
    let mut fichas = dos();
    (fichas[0].name, fichas[0].company) = ("Mario Ruiz".into(), "Ruiz Hermanos S.L.".into());
    let ver = |filas: &[&[&'static str]]| {
        let caso = Caso::new(Kind::Clients, &fichas, &[&[columnas], filas].concat());
        caso.con(Action::Update, &["name", "email", "phone"])
            .comprobar(&ana)
            .1
    };
    let (sin, mail) = ("", "m@example.org");
    for (fila, but) in [
        // Una letra o un apellido más, y todo lo demás distinto.
        (
            ["E-1", "María Ruiz", sin, mail, "600000009", NIF[2]],
            "el nombre, en el correo, en el teléfono ni en el NIF",
        ),
        (
            ["E-1", "Mario Ruiz Prats", sin, sin, "600000009", sin],
            "el nombre ni en el teléfono",
        ),
        (
            ["E-1", "María Ruiz", "Otra Empresa", sin, sin, sin],
            "el nombre ni en la empresa",
        ),
        // Con el NIF de otra persona, ni aunque compartan teléfono.
        (
            ["E-1", "María Ruiz", sin, sin, "600000001", NIF[2]],
            "el nombre ni en el NIF",
        ),
        // Otra persona, desde el teléfono de la empresa.
        (
            ["E-1", "Pedro Gil", "Ruiz Hermanos", mail, "600000001", sin],
            "el nombre ni en el correo",
        ),
    ] {
        por_decidir(&ver(&[&fila])[0], but);
        // Dentro del archivo, el código que llevan dos distintos no es de nadie: entran las dos y se avisa.
        let primera: &[&'static str] = &[
            "Z",
            "Mario Ruiz",
            "Ruiz Hermanos",
            "z@example.org",
            "600000001",
            NIF[0],
        ];
        let mut otra = fila;
        otra[0] = "Z";
        let mut sin_fichas = Caso::new(Kind::Clients, &[], &[columnas, primera, &otra]);
        sin_fichas.input.policy.weak = Action::Review;
        let rows = sin_fichas.comprobar(&ana).1;
        assert_eq!((rows[1].s, rows[1].dup.is_none()), (Outcome::New, true));
        assert!(avisos(&rows[1]).contains(&REPETIDO));
    }
    // Un teléfono que ya comparten varias fichas tampoco dice de quién es.
    let fila: &[&'static str] = &["E-1", "Pedro Gil", sin, sin, "600000001", sin];
    for (compartido, estado) in [(false, Outcome::Duplicate), (true, Outcome::Undecided)] {
        let mut fichas = fichas.clone();
        if compartido {
            fichas[1].phone = fichas[0].phone.clone()
        }
        let caso = Caso::new(Kind::Clients, &fichas, &[columnas, fila]);
        assert_eq!(caso.comprobar(&ana).1[0].s, estado);
        // A quien no ve la otra no se le nota.
        assert_eq!(caso.comprobar(&comercial()).1[0].s, Outcome::Duplicate);
    }
    // Y en el mismo archivo, sin correo, dos nombres distintos son dos personas.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["Z", "Eva Sanz", "Zeta", sin, "600000007", sin],
        &["Z", "Luis Mora", "Zeta", sin, "600000007", sin],
        &["Z", "E. Sanz", "Zeta", sin, "600000007", sin],
    ];
    let estados = |filas: &[&[&'static str]]| -> Vec<Outcome> {
        let (_, rows) = Caso::new(Kind::Clients, &fichas, filas).comprobar(&ana);
        rows.iter().map(|r| r.s).collect()
    };
    // Como lo llevan dos personas, el código no dice que la tercera sea la primera. Si solo lo lleva ella, sí.
    assert_eq!(estados(filas), [Outcome::New; 3]);
    let ella = [filas[0], filas[1], filas[3]];
    assert_eq!(estados(&ella), [Outcome::New, Outcome::Duplicate]);
    // Una errata con los demás datos iguales, o sin ellos, sigue siendo la misma.
    for fila in [
        [
            "E-1",
            "María Ruiz",
            sin,
            "ficha1@example.org",
            "600000009",
            NIF[2],
        ],
        [
            "E-1",
            "Marío Ruiz Prats",
            "Ruiz Hnos",
            sin,
            "600000001",
            sin,
        ],
        ["E-1", "Marío Ruiz Prats", sin, sin, sin, sin],
        // La razón social en la columna del nombre, como en un programa de facturación.
        ["E-1", "RUIZ HERMANOS SL", sin, mail, sin, sin],
        ["E-1", "Pedro Gil", "Ruiz Hermanos", sin, "600000001", sin],
    ] {
        let row = ver(&[&fila]).remove(0);
        assert!(!row.dup.unwrap().weak, "{fila:?}");
    }
    let mut firma = dos();
    (firma[0].name, firma[0].company) = ("Ruiz Hermanos".into(), String::new());
    // La ficha de la empresa es la de una fila que la nombra, salvo que sea la de una persona suya, con su correo o
    // su teléfono.
    for (correo, telefono, but) in [
        (sin, sin, ""),
        ("ficha1@example.org", sin, ""),
        (mail, sin, "el nombre ni en el correo"),
        (sin, "600000009", "el nombre ni en el teléfono"),
    ] {
        let fila = [
            "E-1",
            "Mario Ruiz",
            "Ruiz Hermanos, S.L.",
            correo,
            telefono,
            sin,
        ];
        let caso = Caso::new(Kind::Clients, &firma, &[columnas, &fila]);
        let row = caso.comprobar(&ana).1.remove(0);
        match but {
            "" => assert_eq!((row.s, row.dup.unwrap().weak), (Outcome::Duplicate, false)),
            but => por_decidir(&row, but),
        }
    }
}
#[test]
fn quien_no_ve_los_nif_decide_sobre_la_ficha_que_lleva_el_identificador() {
    let ciega = sin_ver(&[Field::Fiscal]);
    let columnas: &[&'static str] = &["id_externo", "nombre", "telefono", "nif"];
    // Con el NIF de esa ficha, con el de otra o con uno que no tiene nadie, se dice lo mismo.
    let vistas = NIF.map(|nif| {
        let fila = ["E-1", "Berta Mas", "699000111", nif];
        let mut caso = Caso::new(Kind::Clients, &dos(), &[columnas, &fila]);
        caso.input.policy.update = vec!["name".into()];
        let row = caso.comprobar(&ciega).1.remove(0);
        por_decidir(&row, "el nombre ni en el teléfono");
        assert_eq!(row.can, [Action::Fill, Action::Update, Action::Skip]);
        assert!(avisos(&row)[0].contains("ni crear una aparte con él"));
        // No se crea aunque se pida, ni para todas.
        caso.input.policy.weak = Action::Create;
        caso.input.decisions.insert(2, Action::Create);
        assert_eq!(caso.comprobar(&ciega).1[0].s, Outcome::Undecided);
        caso.input.decisions.insert(2, Action::Update);
        assert_eq!(caso.comprobar(&ciega).1[0].s, Outcome::Updated);
        (avisos(&row).join(" "), row.dup.unwrap().label)
    });
    assert!(vistas[0] == vistas[1] && vistas[1] == vistas[2]);
}
#[test]
fn la_referencia_de_un_producto_con_su_propio_identificador_se_decide() {
    // Las referencias se han corrido una posición, y al primero le han retocado el nombre.
    let ana = Principal::owner("ana");
    let filas: &[&[&'static str]] = &[
        &["R-2", "Silla de roble", "55", "X-1"],
        &["R-3", "Mesa", "210", "X-2"],
    ];
    let mut caso = catalogo(filas, &["reference", "name", "unit"]);
    for (id, name) in [(1, "Silla"), (2, "Mesa")] {
        let producto = serde_json::json!({"id": id, "name": name, "unit": 1_000, "rate": 21, "active": true, "reference": format!("R-{id}"), "ext": format!("X-{id}")});
        caso.toca(sales::PRODUCTS, id, &producto, |_| {});
    }
    let (_, rows) = caso.comprobar(&ana);
    por_decidir(&rows[0], "la referencia, en el nombre ni en el precio");
    // El que tiene la referencia ya es otra fila: aparte entraría sin ella.
    let ofrece = [Action::Create, Action::Fill, Action::Update, Action::Skip];
    assert_eq!(rows[0].can, ofrece);
    let ajena = "La referencia de esta fila pertenece a otro producto (Mesa) y no se cambiará.";
    assert_eq!(
        (rows[0].dup.as_ref().unwrap().id.as_str(), avisos(&rows[0])),
        ("1", vec![ajena])
    );
    assert_eq!(
        (rows[1].s, &*rows[1].dup.as_ref().unwrap().id),
        (Outcome::Updated, "2")
    );
    caso.input.decisions.insert(1, Action::Update);
    caso.input.decisions.insert(2, Action::Update);
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    let hay = |r: &str, n: &str, u: i64, e: &str| (r.into(), n.into(), u, e.into());
    let quedan = [
        hay("R-1", "Silla de roble", 5_500, "X-1"),
        hay("R-3", "Mesa", 21_000, "X-2"),
    ];
    assert_eq!(productos(&caso), quedan);
}
#[test]
fn el_numero_de_una_factura_con_su_propio_identificador_se_decide() {
    // La numeración se ha corrido una posición: la 1 es ahora la 2, que ya es otra.
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &[
        "id_externo",
        "serie",
        "numero",
        "cliente",
        "emision",
        "total",
        "observaciones",
    ];
    let campos = ["series", "number", "date", "total", "notes"];
    let hay = |id: u64, serie: &str, number: &str, total: i64, ext: &str| Past {
        id,
        series: serie.into(),
        number: number.into(),
        name: "Propia".into(),
        total,
        ext: ext.into(),
        ..sin_desglose()
    };
    let con = |guardadas: &[Past], filas: &[&[&'static str]]| {
        let caso = Caso::new(Kind::Invoices, &dos(), &[&[columnas], filas].concat());
        for p in guardadas {
            caso.toca(records::PAST, p.id, p, |_| {})
        }
        caso.con(Action::Update, &campos)
    };
    let quedan = |caso: &Caso| -> Vec<(String, String, i64, String)> {
        let lista: Vec<Past> = records::list(&caso.db, records::PAST).unwrap();
        let datos = |p: Past| (p.own_key(), p.ext, p.total, p.notes);
        lista.into_iter().map(datos).collect()
    };
    let queda = |k: &str, e: &str, t, n: &str| (k.to_owned(), e.to_owned(), t, n.to_owned());
    let dia = "2030-01-10";
    let corridas: &[&[&'static str]] = &[
        &["X-1", "", "2", "Propia", dia, "100", "una"],
        &["X-2", "", "3", "Propia", dia, "200", "dos"],
    ];
    let dos_facturas = [
        hay(1, "", "1", 10_000, "X-1"),
        hay(2, "", "2", 20_000, "X-2"),
    ];
    let mut caso = con(&dos_facturas, corridas);
    let ajeno = "El número de esta fila pertenece a otra factura (2 · Propia) y no se cambiará.";
    for general in [Action::Review, Action::Create] {
        caso.input.policy.weak = general;
        let (_, rows) = caso.comprobar(&ana);
        por_decidir(&rows[0], "el número");
        // Aparte repetiría el número de la otra.
        assert_eq!(rows[0].can, [Action::Fill, Action::Update, Action::Skip]);
        assert_eq!(rows[0].dup.as_ref().unwrap().id, "1");
        let repite =
            "No se puede crear aparte: en el CRM ya está la serie, el número y el ejercicio.";
        assert_eq!(avisos(&rows[0]), [repite, ajeno]);
        // La otra trae un número que no tiene nadie: puede ser una nueva, y se decide.
        assert_eq!(rows[1].dup.as_ref().unwrap().id, "2");
        assert_eq!(rows[1].can, LAS_CUATRO);
        let nueva = general == Action::Create;
        assert_eq!(rows[1].s == Outcome::New, nueva);
        assert_eq!(caso.plan().len(), usize::from(nueva));
    }
    // Al actualizarlas reciben lo demás, y el número se queda en la otra.
    caso.input.decisions = [(2, Action::Update), (3, Action::Update)].into();
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    let dos_iguales = [
        queda("|1|2030", "X-1", 10_000, "una"),
        queda("|3|2030", "X-2", 20_000, "dos"),
    ];
    assert_eq!(quedan(&caso), dos_iguales);
    // Libre ya el 2, repetir el archivo se lo pone.
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(quedan(&caso)[0].0, "|2|2030");

    // Si la que tiene el número no lleva identificador, o el de la fila no es de ninguna, manda el número. Si lo
    // lleva, ni la casilla decide por ella, y al actualizar la del código no se queda con el número de la otra, ni
    // con la serie o el ejercicio que lo harían igual.
    let ajena = |serie: &str, number: &str, date: &str| Past {
        name: "Zeta".into(),
        client: 0,
        date: date.into(),
        ..hay(2, serie, number, 20_000, "X-2")
    };
    for (guardadas, fila, duda, id, clave) in [
        (
            [hay(1, "", "1", 10_000, "X-1"), hay(2, "", "2", 20_000, "")],
            ["X-1", "", "2", "Propia", dia, "100", ""],
            false,
            "2",
            "|2|2030",
        ),
        (
            dos_facturas.clone(),
            ["X-9", "", "2", "Propia", dia, "100", ""],
            false,
            "2",
            "|2|2030",
        ),
        // Con el número y el cliente de una es esa, lleve el código que lleve.
        (
            dos_facturas.clone(),
            ["X-1", "", "2", "Propia", dia, "150", ""],
            false,
            "2",
            "|2|2030",
        ),
        (
            [hay(1, "", "1", 10_000, "X-1"), ajena("", "2", dia)],
            ["X-1", "", "2", "Propia", dia, "150", ""],
            true,
            "1",
            "|1|2030",
        ),
        (
            [hay(1, "A", "1", 10_000, "X-1"), ajena("B", "1", dia)],
            ["X-1", "B", "1", "Propia", "2030-01-11", "150", ""],
            true,
            "1",
            "a|1|2030",
        ),
        (
            [hay(1, "", "1", 10_000, "X-1"), ajena("", "1", "2031-01-10")],
            ["X-1", "", "1", "Propia", "2031-01-10", "150", ""],
            true,
            "1",
            "|1|2030",
        ),
    ] {
        let mut caso = con(&guardadas, &[&fila]);
        caso.input.policy.own_ids = true;
        let (_, rows) = caso.comprobar(&ana);
        let dup = rows[0].dup.as_ref().unwrap();
        let estado = if duda {
            Outcome::Undecided
        } else {
            Outcome::Updated
        };
        assert_eq!((rows[0].s, &*dup.id, dup.weak), (estado, id, duda));
        assert!(!dup.settles);
        let nombra = avisos(&rows[0])
            .iter()
            .any(|a| a.contains("otra factura (") && a.contains(" · Zeta)"));
        assert_eq!(nombra, duda, "{fila:?}");
        caso.input.decisions.insert(2, Action::Update);
        let (a, _) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        let ahora: Past = records::one(&caso.db, records::PAST, id.parse().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            (&*ahora.own_key(), ahora.total),
            (clave, if fila[5] == "150" { 15_000 } else { 10_000 })
        );
    }
    // El que una fila le ha dado ya a la suya tampoco se repite, vaya delante o detrás.
    let una = [hay(1, "", "1", 10_000, "X-1")];
    let suya: &[&'static str] = &["X-1", "", "9", "Propia", dia, "100", ""];
    let nueva: &[&'static str] = &["X-7", "", "9", "Propia", dia, "300", ""];
    let con = |filas: &[&[&'static str]], suya: u32| {
        let mut caso = con(&una, filas);
        caso.input.decisions.insert(suya, Action::Update);
        caso.comprobar(&ana).1
    };
    let rows = con(&[nueva, suya], 3);
    assert_eq!((rows[0].s, rows[1].s), (Outcome::New, Outcome::Duplicate));
    let usado = "El número de esta fila ya lo usa la fila 2 de este archivo y no se cambiará.";
    assert!(avisos(&rows[1]).contains(&usado));
    let rows = con(&[suya, nueva], 2);
    assert_eq!(
        (rows[0].s, rows[1].s),
        (Outcome::Updated, Outcome::Duplicate)
    );
    assert_eq!(rows[1].dup.as_ref().unwrap().row, 2);
}
#[test]
fn el_cero_del_codigo_postal_no_se_pone_a_una_direccion_de_otro_pais() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &["nombre", "email", "telefono", "nif", "cp"];
    let puesto =
        |cp: &str| format!("Código postal: se ha añadido el cero inicial que faltaba ({cp}).");
    // Fichas nuevas: lo dice el prefijo del teléfono o el NIF-IVA. Sin saberlo, se pone y se avisa.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["Uno", "", "", "", "8001"],
        &["Dos", "", "+34 93 000 00 00", "", "8001"],
        &["Tres", "", "+32 2 555 12 34", "", "1000"],
        &["Cuatro", "", "", "BE0123456789", "1000"],
        &["Cinco", "", "+44 20 7946 0958", "", "SW1A 1AA"],
    ];
    let caso = Caso::new(Kind::Clients, &[], filas);
    let (a, rows) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    let quedan: Vec<String> = caso.fichas().into_iter().map(|c| c.profile.zip).collect();
    assert_eq!(quedan, ["08001", "08001", "1000", "1000", "SW1A 1AA"]);
    for (i, r) in rows.iter().enumerate() {
        let dice = if i < 2 { vec![puesto("08001")] } else { vec![] };
        assert_eq!(avisos(r), dice, "fila {}", r.n);
    }
    // Una que ya está: manda el país que consta en ella y, si no consta, lo que se sepa de las dos.
    let con = |pais: &str, nif: &str, telefono: &'static str, act: Action| {
        let mut fichas = dos();
        fichas[0].profile.country = pais.into();
        fichas[0].profile.tax = nif.into();
        fichas[0].phone.clear();
        let fila: &[&'static str] = &["Propia", "ficha1@example.org", telefono, "", "1000"];
        Caso::new(Kind::Clients, &fichas, &[columnas, fila]).con(act, &["zip"])
    };
    let belga = "+32 2 555 12 34";
    for (pais, nif, telefono, queda) in [
        ("Bélgica", "", "", "1000"),
        ("", "BE0123456789", "", "1000"),
        ("", "", belga, "1000"),
        ("España", "", belga, "01000"),
        ("", "", "", "01000"),
    ] {
        for act in [Action::Update, Action::Fill] {
            let caso = con(pais, nif, telefono, act);
            let (a, rows) = caso.comprobar(&ana);
            let dice = if queda == "1000" {
                vec![]
            } else {
                vec![puesto(queda)]
            };
            assert_eq!(avisos(&rows[0]), dice, "{pais} {nif} {telefono}");
            caso.guardar(&ana, &a).unwrap();
            assert_eq!(
                caso.fichas()[0].profile.zip,
                queda,
                "{pais} {nif} {telefono}"
            );
        }
    }
    // La dirección pesa más que el teléfono, y con cero o sin él es el mismo código que ya tiene la ficha.
    let columnas_ = ["nombre", "telefono", "cp", "ciudad", "provincia"];
    for (cp, ciudad, provincia, queda) in [
        ("3181", "Torrevieja", "Alicante", "03181"),
        ("3181", "", "Alicante/Alacant", "03181"),
        ("3181", "Torrevieja (Alicante)", "", "03181"),
        ("7001", "Palma", "", "07001"),
        // No es el de esa provincia: no dice nada.
        ("5000", "Córdoba", "Córdoba", "5000"),
        ("1000", "Bruselas", "", "1000"),
    ] {
        let fila = ["John Smith", "+44 7700 900123", cp, ciudad, provincia];
        let caso = Caso::new(Kind::Clients, &[], &[&columnas_, &fila]);
        let (a, _) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        assert_eq!(caso.fichas()[0].profile.zip, queda, "{fila:?}");
    }
    for (tiene, telefono, queda) in [
        ("03181", "+44 7700 900123", "03181"),
        ("3181", "+44 7700 900123", "3181"),
    ] {
        let mut fichas = dos();
        fichas[0].phone.clear();
        fichas[0].profile.tax.clear();
        fichas[0].profile.zip = tiene.into();
        let fila: &[&'static str] = &["Propia", "ficha1@example.org", telefono, "", "3181"];
        let caso =
            Caso::new(Kind::Clients, &fichas, &[columnas, fila]).con(Action::Update, &["zip"]);
        let (a, rows) = caso.comprobar(&ana);
        assert_eq!(rows[0].s, Outcome::Duplicate, "{tiene}");
        assert!(a.counts.update == 0 && caso.fichas()[0].profile.zip == queda);
    }
    // Uno de otro país, escrito como allí, no es un error si lo dice la ficha. Sin saberlo, sí.
    for (pais, cp, estado) in [
        ("Reino Unido", "SW1A 2AA", Outcome::Updated),
        ("Portugal", "1000-002", Outcome::Updated),
        ("", "SW1A 2AA", Outcome::Failed),
        ("España", "SW1A 2AA", Outcome::Failed),
    ] {
        let mut fichas = dos();
        fichas[0].profile.country = pais.into();
        fichas[0].phone.clear();
        fichas[0].profile.tax.clear();
        let fila: &[&'static str] = &["Propia", "ficha1@example.org", "", "", cp];
        let mut caso = Caso::new(Kind::Clients, &fichas, &[columnas, fila])
            .con(Action::Update, &["zip", "name"]);
        let (_, rows) = caso.comprobar(&ana);
        assert_eq!(rows[0].s, estado, "{pais} {cp}");
        let error =
            format!("Código postal: «{cp}» no es un código postal español de cinco cifras.");
        assert_eq!(
            avisos(&rows[0]).contains(&&*error),
            estado == Outcome::Failed
        );
        // Con la casilla de los datos incorrectos se deja el que haya y se dice.
        caso.input.policy.lenient = true;
        let row = caso.comprobar(&ana).1.remove(0);
        assert!(row.s != Outcome::Failed);
        assert_eq!(row.lost.len(), usize::from(estado == Outcome::Failed));
    }
    // En una ficha nueva, lo de siempre.
    let solo: &[&[&'static str]] = &[&["nombre", "cp"], &["Uno", "SW1A 2AA"]];
    assert_eq!(
        Caso::new(Kind::Clients, &[], solo).comprobar(&ana).1[0].s,
        Outcome::Failed
    );
    // A quien no ve los datos fiscales no se le dice de qué país es la ficha.
    let ciega = sin_ver(&[Field::Fiscal]);
    for pais in ["Bélgica", "España"] {
        let row = con(pais, "", "", Action::Update)
            .comprobar(&ciega)
            .1
            .remove(0);
        assert!(avisos(&row).contains(&&*puesto("01000")), "{pais}");
    }
    // Aparte de una que solo se parece, el país de esta no cuenta.
    let mut fichas = dos();
    fichas[0].profile.country = "Bélgica".into();
    let filas: &[&[&'static str]] = &[columnas, &["Otra", "", "600 000 001", "", "1000"]];
    let mut caso = Caso::new(Kind::Clients, &fichas, filas);
    assert_eq!(caso.comprobar(&ana).1[0].s, Outcome::Undecided);
    caso.input.decisions.insert(2, Action::Create);
    let (a, rows) = caso.comprobar(&ana);
    assert_eq!(avisos(&rows[0]), [puesto("01000")]);
    caso.guardar(&ana, &a).unwrap();
    assert_eq!(caso.fichas()[2].profile.zip, "01000");
}
#[test]
fn una_fila_sin_apellidos_no_recorta_el_nombre_de_la_ficha() {
    let ana = Principal::owner("ana");
    let mut fichas = dos();
    fichas[0].name = "Marta Ferrer".into();
    let con = |columnas: &[&'static str], fila: &[&'static str]| {
        let caso = Caso::new(Kind::Clients, &fichas, &[columnas, fila]);
        caso.con(Action::Update, &["name", "city"])
    };
    let nombre = |caso: &Caso| {
        let (a, rows) = caso.comprobar(&ana);
        let dice = avisos(&rows[0]).join(" ");
        caso.guardar(&ana, &a).unwrap();
        (caso.fichas()[0].name.clone(), dice)
    };
    let columnas = ["nombre", "apellidos", "email", "ciudad", "id_crm"];
    // Con un nombre que no se parece, el correo no basta para saber que es ella: lo dice su identificador.
    let otro = |nombre: &str| ["Berta", "Mar"].contains(&nombre);
    let fila = |nombre: &'static str, apellidos| {
        let id = if otro(nombre) { "1" } else { "" };
        [nombre, apellidos, "ficha1@example.org", "Vic", id]
    };
    let dice = "Nombre: la fila no trae los apellidos y se conserva el de la ficha, «Marta Ferrer». Para acortarlo, hazlo en ella o marca la casilla de vaciar.";
    for (nuevo, apellidos, queda, avisa) in [
        ("Marta", "", "Marta Ferrer", true),
        ("MARTA", "", "Marta Ferrer", true),
        ("Marta", "Ferrer Gil", "Marta Ferrer Gil", false),
        ("Berta", "", "Berta", false),
        // No es su nombre: son otras letras.
        ("Mar", "", "Mar", false),
    ] {
        let caso = con(&columnas, &fila(nuevo, apellidos));
        let avisado = if avisa { dice } else { "" };
        assert_eq!(
            nombre(&caso),
            (queda.into(), avisado.into()),
            "{nuevo} {apellidos}"
        );
        assert_eq!(caso.fichas()[0].profile.city, "Vic");
    }
    // La comparación dice que se conserva.
    let row = con(&columnas, &fila("Marta", ""))
        .comprobar(&ana)
        .1
        .remove(0);
    let diffs = &row.dup.unwrap().diffs;
    assert!(diffs.contains(&(
        "Nombre".into(),
        "Marta Ferrer".into(),
        "Marta".into(),
        false
    )));
    // Si no trae nada más, no se dice que ya tenía estos datos.
    let sola = con(&["nombre", "apellidos", "email"], &fila("Marta", "")[..3]);
    let nada = "No hay nada más que cambiar.";
    assert_eq!(
        nombre(&sola),
        ("Marta Ferrer".into(), format!("{dice} {nada}"))
    );
    // Sin la columna, el nombre es el que es. Con la casilla de vaciar o escrito a mano, es lo que se quiere.
    let corto = ("Marta".to_owned(), String::new());
    let sin = con(&["nombre", "email"], &["Marta", "ficha1@example.org"]);
    assert_eq!(nombre(&sin), corto);
    let mut caso = con(&columnas, &fila("Marta", ""));
    caso.input.policy.clear = true;
    assert_eq!(nombre(&caso), corto);
    for (antes, campo, escrito) in [("Marta", "apellidos", ""), ("Marta F.", "nombre", "Marta")] {
        let mut caso = con(&columnas, &fila(antes, ""));
        caso.input.fixes.insert((2, campo.into()), escrito.into());
        assert_eq!(nombre(&caso), corto, "{campo}");
    }
}
#[test]
fn una_oportunidad_con_el_codigo_de_su_ficha_es_la_misma_si_solo_cambia_el_nombre() {
    let ana = Principal::owner("ana");
    let mut fichas = dos();
    fichas[0].deals[0].ext = "E-1".into();
    fichas[0].deals[0].close = "2030-05-01".into();
    let columnas: &[&'static str] = &["id_externo", "nombre", "cliente", "importe", "cierre"];
    let ver = |fichas: &[Contact], n: usize, fila: &[&'static str], quien: &Principal| {
        let caso = Caso::new(Kind::Deals, fichas, &[&columnas[..n], &fila[..n]]);
        caso.con(Action::Update, &["name"])
            .comprobar(quien)
            .1
            .remove(0)
    };
    let dia = "01/05/2030";
    assert_eq!(
        ver(&fichas, 5, &["E-1", "Tienda", "Propia", "900", dia], &ana).s,
        Outcome::Updated
    );
    // Con otro importe u otra fecha, sin alguno de los dos en el archivo o si no los ve, se decide.
    let ciega = persona(
        "eva",
        &[(A::Ver, perms::ALL), (A::Importar, perms::ALL)],
        &[],
    );
    for (n, importe, cierre, quien, but) in [
        (5, "300", dia, &ana, "el nombre ni en el importe"),
        (
            5,
            "900",
            "01/05/2031",
            &ana,
            "el nombre ni en la fecha de cierre",
        ),
        (4, "900", "", &ana, "el nombre"),
        (5, "900", dia, &ciega, "el nombre"),
    ] {
        let row = ver(
            &fichas,
            n,
            &["E-1", "Tienda", "Propia", importe, cierre],
            quien,
        );
        por_decidir(&row, but);
    }
    fichas[0].deals[0].amount = 0;
    let row = ver(&fichas, 5, &["E-1", "Tienda", "Propia", "", dia], &ana);
    por_decidir(&row, "el nombre");
}
#[test]
fn la_oportunidad_que_no_se_ve_no_se_descubre_por_su_identificador() {
    // Ve todas las fichas, pero solo las oportunidades de las suyas.
    let quien = luis(&[
        (M::Contactos, &[A::Ver], perms::ALL),
        (M::Oportunidades, &[A::Ver, A::Importar], perms::OWN),
    ]);
    let columnas: &[&'static str] = &["id_externo", "nombre", "cliente"];
    for nombre in ["Web nueva", "Tienda"] {
        let mut fichas = dos();
        fichas[0].deals.clear();
        fichas[1].deals[0].name = "Tienda".into();
        let caso = Caso::new(
            Kind::Deals,
            &fichas,
            &[columnas, &["O-2", nombre, "Propia"]],
        );
        let row = caso.comprobar(&quien).1.remove(0);
        let neutro = "El identificador externo de esta fila no se puede usar y no se guardará.";
        assert_eq!((row.s, avisos(&row)), (Outcome::New, vec![neutro]));
        assert!(row.dup.is_none());
    }
}
#[test]
fn los_importes_de_otra_factura_no_se_prestan_mientras_no_conste_que_es_ella() {
    let ana = Principal::owner("ana");
    // Sin columnas de IVA ni de total. La otra lleva 1.000 de base, 210 de IVA y 150 de IRPF.
    let columnas: &[&'static str] = &[
        "id_externo",
        "numero",
        "cliente",
        "emision",
        "base",
        "cobrado",
        "estado",
    ];
    let con = |fila: &[&'static str]| {
        let caso = Caso::new(Kind::Invoices, &dos(), &[columnas, fila]);
        caso.toca(records::PAST, 1, &factura(), |_| {});
        caso.con(Action::Update, &["number", "date", "base", "total", "paid"])
    };
    // Una factura exenta de otro cliente, cobrada: se puede decidir, y aparte entra con lo suyo.
    let mut caso = con(&["F-1", "4", "Secreta", "2030-02-10", "100", "100", "Cobrada"]);
    let row = caso.comprobar(&ana).1.remove(0);
    por_decidir(
        &row,
        "el número, en el cliente, en la fecha ni en los importes",
    );
    // Lo calculado no se enseña como si viniera en el archivo.
    let campos: Vec<&str> = row
        .dup
        .as_ref()
        .unwrap()
        .diffs
        .iter()
        .map(|d| &*d.0)
        .collect();
    assert!(!campos.iter().any(|c| c.contains("Total")), "{campos:?}");
    caso.input.decisions.insert(2, Action::Create);
    let (a, _) = caso.comprobar(&ana);
    caso.guardar(&ana, &a).unwrap();
    let nueva: Past = records::one(&caso.db, records::PAST, 2).unwrap().unwrap();
    assert_eq!(
        (nueva.total, nueva.paid, nueva.state),
        (10_000, 10_000, PastState::Paid)
    );
    // Y la que solo cuadra con el IVA que ya tiene, también se puede decidir.
    let mut caso = con(&[
        "F-1",
        "H-7",
        "Propia",
        "2030-01-11",
        "1000",
        "1060",
        "Cobrada",
    ]);
    por_decidir(&caso.comprobar(&ana).1[0], "el número ni en la fecha");
    caso.input.decisions.insert(2, Action::Update);
    assert_eq!(caso.comprobar(&ana).1[0].s, Outcome::Updated);
}
#[test]
fn una_factura_se_confirma_con_los_importes_que_trae_el_archivo() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &[
        "id_externo",
        "numero",
        "cliente",
        "emision",
        "base",
        "iva_pct",
    ];
    let ver = |cliente: &'static str, base: &'static str, name: &str| {
        let fila = ["F-1", "H-1", cliente, "2031-01-10", base, "21"];
        let caso = Caso::new(Kind::Invoices, &dos(), &[columnas, &fila]);
        caso.toca(records::PAST, 1, &factura(), |p| {
            if !name.is_empty() {
                p["client"] = 0.into();
                p["name"] = name.into()
            }
        });
        caso.con(Action::Update, &["date"])
            .comprobar(&ana)
            .1
            .remove(0)
    };
    // La retención que ya tiene no la contradice un archivo que no la trae.
    assert_eq!(ver("Propia", "1000", "").s, Outcome::Updated);
    por_decidir(&ver("Propia", "900", ""), "la fecha ni en los importes");
    // Un cliente sin ficha es el mismo se escriba como se escriba su forma jurídica.
    assert_eq!(ver("Acme SL", "1000", "Acme, S.L.").s, Outcome::Updated);
    por_decidir(
        &ver("Zeta SL", "1000", "Acme, S.L."),
        "el cliente ni en la fecha",
    );
}
#[test]
fn completar_un_registro_sin_huecos_dice_que_no_cambia_nada() {
    let ana = Principal::owner("ana");
    let filas: &[&[&'static str]] = &[
        &["id_externo", "nombre", "email"],
        &["E-1", "Berta Mas", "b@example.org"],
    ];
    let mut caso = Caso::new(Kind::Clients, &dos(), filas);
    caso.input.decisions.insert(2, Action::Fill);
    let row = caso.comprobar(&ana).1.remove(0);
    let nada = "No se cambiará nada: el que ya está no tiene vacío ninguno de estos datos.";
    assert_eq!((row.s, avisos(&row)), (Outcome::Duplicate, vec![nada]));
}
#[test]
fn una_decision_que_ya_no_se_puede_tomar_da_paso_al_criterio_general() {
    let ana = Principal::owner("ana");
    let filas: &[&[&'static str]] = &[
        &["id_externo", "numero", "cliente", "emision", "total"],
        &["F-1", "4", "Propia", "2030-02-10", "300"],
    ];
    let caso = Caso::new(Kind::Invoices, &dos(), filas);
    caso.toca(records::PAST, 1, &factura(), |_| {});
    let mut caso = caso.con(Action::Update, &["number", "total"]);
    caso.input.decisions.insert(2, Action::Create);
    assert_eq!(caso.comprobar(&ana).1[0].s, Outcome::New);
    // Con la casilla es una coincidencia segura, y crear aparte ya no está entre las opciones.
    caso.input.policy.own_ids = true;
    assert_eq!(caso.comprobar(&ana).1[0].s, Outcome::Updated);
}
#[test]
fn las_oportunidades_que_ya_comparten_identificador_no_se_pisan() {
    // Como las dejaba la importación cuando no miraba que el identificador fuera de una sola.
    let mut fichas = dos();
    fichas[1].deals[0].ext = "O-1".into();
    fichas[1].deals[0].name = "App".into();
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "id_externo", "importe"],
        &["Web", "Propia", "O-1", "150"],
        &["App", "Secreta", "o-1", "250"],
    ];
    let campos = ["name", "amount"];
    let caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    let ana = Principal::owner("ana");
    let (a, rows) = caso.comprobar(&ana);
    for r in &rows {
        let dup = r.dup.as_ref().unwrap();
        assert_eq!(
            (r.s, dup.by.as_str()),
            (Outcome::Updated, "el identificador externo")
        );
    }
    caso.guardar(&ana, &a).unwrap();
    let ventas = |caso: &Caso| -> Vec<(String, i64)> {
        let ventas = caso.fichas().into_iter().flat_map(|c| c.deals);
        ventas.map(|d| (d.name, d.amount)).collect()
    };
    assert_eq!(
        ventas(&caso),
        [("Web".into(), 15_000), ("App".into(), 25_000)]
    );
    // Con otro nombre, la de su cliente. Que la otra sea de una ficha que no alcanza no le afecta.
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "id_externo", "importe", "cierre"],
        &["Tienda", "Propia", "O-1", "900", ""],
    ];
    let caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    let (a, _) = caso.comprobar(&comercial());
    caso.guardar(&comercial(), &a).unwrap();
    assert_eq!(
        ventas(&caso),
        [("Tienda".into(), 90_000), ("App".into(), 90_000)]
    );
    // Sin identificador en el archivo, se reconoce por el cliente y el nombre, y así lo dice.
    let filas: &[&[&'static str]] = &[&["nombre", "cliente"], &["Web", "Propia"]];
    let (_, rows) = Caso::new(Kind::Deals, &fichas, filas).comprobar(&ana);
    assert_eq!(rows[0].dup.as_ref().unwrap().by, "el cliente y el nombre");
}
#[test]
fn un_guion_no_es_un_identificador() {
    let ana = Principal::owner("ana");
    let ventas: &[&[&'static str]] = &[
        &["nombre", "cliente", "id_externo"],
        &["Una", "Propia", "-"],
        &["Otra", "Propia", "-"],
        &["Más", "Propia", ""],
    ];
    let facturas: &[&[&'static str]] = &[
        &["numero", "cliente", "emision", "total", "id_externo"],
        &["H-7", "Propia", "2030-01-10", "10", "-"],
        &["H-8", "Propia", "2030-01-10", "10", "-"],
        &["H-9", "Propia", "2030-01-10", "10", ""],
    ];
    for (tipo, filas) in [(Kind::Deals, ventas), (Kind::Invoices, facturas)] {
        let mut fichas = dos();
        fichas[1].deals[0].ext = "-".into();
        let caso = Caso::new(tipo, &fichas, filas);
        let con_guion = Past {
            ext: "-".into(),
            ..factura()
        };
        caso.toca(records::PAST, 1, &con_guion, |_| {});
        assert_eq!(caso.comprobar(&ana).0.counts.new, 3);
    }
    // Clientes, productos y proyectos: ni se confunden entre sí, ni con el que lo tenga guardado.
    for signos in ["-", " — ", "...", "/"] {
        let clientes: &[&[&'static str]] = &[
            &["nombre", "id_externo"],
            &["Una", signos],
            &["Otra", signos],
        ];
        let mut fichas = dos();
        fichas[1].profile.ext = "-".into();
        let caso = Caso::new(Kind::Clients, &fichas, clientes).con(Action::Update, &["name"]);
        let (a, _) = caso.comprobar(&ana);
        assert_eq!(a.counts.new, 2, "{signos}");
        caso.guardar(&ana, &a).unwrap();
        let fichas = caso.fichas();
        assert_eq!(fichas[1].name, "Secreta");
        assert!(fichas[2..].iter().all(|c| c.profile.ext.is_empty()));

        let filas: &[&[&'static str]] =
            &[&[signos, "Una", "10", signos], &[signos, "Otra", "20", ""]];
        let caso = catalogo(filas, &["name", "unit"]);
        let viejo = serde_json::json!({"id": 1, "name": "Tarifa", "unit": 2000, "rate": 21, "active": true, "reference": "-", "ext": "-"});
        caso.toca(sales::PRODUCTS, 1, &viejo, |_| {});
        let (a, rows) = caso.comprobar(&ana);
        assert!(rows.iter().all(|r| r.s == Outcome::New), "{signos}");
        caso.guardar(&ana, &a).unwrap();
        let hay = |r: &str, n: &str, u: i64| (r.into(), n.into(), u, r.into());
        let quedan = [
            hay("-", "Tarifa", 2_000),
            hay("", "Una", 1_000),
            hay("", "Otra", 2_000),
        ];
        assert_eq!(productos(&caso), quedan);

        let proyectos: &[&[&'static str]] = &[
            &["proyecto", "id_externo", "tarea"],
            &["Una", signos, "a"],
            &["Otra", signos, "b"],
        ];
        // El que ya está es de Rosa: la propietaria lo ve y Luis, no.
        let guardado = kanban::Project::imported(
            kanban::Sheet {
                title: "Vieja".into(),
                assigned: "rosa".into(),
                ext: "-".into(),
                ..Default::default()
            },
            String::new(),
        );
        let caso = Caso::new(Kind::Projects, &dos(), proyectos);
        caso.ajusta(|s| s["projects"]["K-01"] = serde_json::to_value(guardado).unwrap());
        for quien in [&ana, &comercial()] {
            let (a, _) = caso.comprobar(quien);
            assert_eq!(a.counts.records_new, 2, "{signos}");
        }
    }
    // El guion no quita el que haya, tampoco con la casilla de vaciar. La celda vacía, con ella, sí.
    for (celda, queda) in [("-", "E-1"), ("", "")] {
        let filas: &[&[&'static str]] = &[
            &["nombre", "email", "id_externo"],
            &["Propia", "ficha1@example.org", celda],
        ];
        let mut caso = Caso::new(Kind::Clients, &dos(), filas).con(Action::Update, &["ext"]);
        caso.input.policy.clear = true;
        let (a, _) = caso.comprobar(&ana);
        caso.guardar(&ana, &a).unwrap();
        assert_eq!(caso.fichas()[0].profile.ext, queda);
    }
    // Y si la reconoce por él, lo dice.
    let filas: &[&[&'static str]] = &[facturas[0], &["H-9", "Propia", "2030-01-10", "10", "F-1"]];
    let caso = Caso::new(Kind::Invoices, &dos(), filas);
    caso.toca(records::PAST, 1, &factura(), |_| {});
    let (_, rows) = caso.comprobar(&ana);
    assert_eq!(rows[0].dup.as_ref().unwrap().by, "el identificador externo");
}
#[test]
fn vaciar_el_importe_o_la_probabilidad_de_una_oportunidad_los_vacia() {
    let ana = Principal::owner("ana");
    let mut fichas = dos();
    fichas[0].deals[0].prob = 50;
    let filas: &[&[&'static str]] = &[
        &["nombre", "cliente", "importe", "probabilidad"],
        &["Web", "Propia", "", "0"],
    ];
    let campos = ["amount", "prob"];
    let mut caso = Caso::new(Kind::Deals, &fichas, filas).con(Action::Update, &campos);
    assert_eq!(caso.comprobar(&ana).0.counts.update, 0);
    caso.input.policy.clear = true;
    let (a, rows) = caso.comprobar(&ana);
    let diffs = &rows[0].dup.as_ref().unwrap().diffs;
    assert!(diffs.len() == 2 && diffs.iter().all(|d| d.2.is_empty() && d.3));
    let datos = || {
        let deal = caso.fichas().remove(0).deals.remove(0);
        (deal.amount, deal.prob)
    };
    let lote = caso.guardar(&ana, &a).unwrap();
    assert_eq!(datos(), (0, 0));
    USER.sync_scope(ana, || apply::undo(&caso.db, lote, "x", true))
        .unwrap();
    assert_eq!(datos(), (90_000, 50));
}
