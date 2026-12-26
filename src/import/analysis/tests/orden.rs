//! De quién es cada fila: la misma regla, con los mismos casos, para los cinco tipos (`order.rs`).
use super::*;

/// Un tipo de datos con sus columnas: la primera es el identificador externo.
struct Tipo {
    nombre: &'static str,
    kind: Kind,
    columnas: &'static [&'static str],
    /// Campos que se actualizan.
    campos: &'static [&'static str],
    /// Los tres registros que ya están, uno nuevo y el primero con solo el nombre o el número cambiado. Sin el
    /// identificador externo.
    hay: [&'static [&'static str]; 3],
    nuevo: &'static [&'static str],
    cambiado: &'static [&'static str],
    /// Cambiado así, ya no tiene su identidad: si se pide, se crea aparte.
    aparte: bool,
    /// El nuevo tiene el teléfono de otras fichas: se pregunta, lleve código o no.
    parecido: bool,
    /// Tiene un dato que es de uno solo: el correo, la referencia o el número. Sin él, otro código dice que es otro.
    clave: bool,
}
const FICHA: &[&str] = &["name", "company", "email", "phone", "tax"];
const TIPOS: [Tipo; 12] = [
    Tipo {
        nombre: "clientes solo con el nombre",
        kind: Kind::Clients,
        columnas: &["nombre"],
        campos: FICHA,
        hay: [&["Rosa Mas"], &["Pau Sala"], &["Mar Pons"]],
        nuevo: &["Unai Gil"],
        cambiado: &["Rosa Mas Vila"],
        aparte: true,
        parecido: false,
        clave: false,
    },
    Tipo {
        nombre: "clientes",
        kind: Kind::Clients,
        columnas: &["nombre", "empresa", "email", "telefono"],
        campos: FICHA,
        hay: [
            &["Rosa Mas", "Mas S.L.", "rosa@example.org", "600000011"],
            &["Pau Sala", "Sala S.L.", "pau@example.org", "600000012"],
            &["Mar Pons", "Mas S.L.", "mar@example.org", "600000011"],
        ],
        nuevo: &["Unai Gil", "Mas S.L.", "unai@example.org", "600000014"],
        cambiado: &["Rosa Mas Vila", "Mas S.L.", "rosa@example.org", "600000011"],
        aparte: false,
        parecido: false,
        clave: true,
    },
    Tipo {
        nombre: "clientes sin correo",
        kind: Kind::Clients,
        columnas: &["nombre", "telefono"],
        campos: FICHA,
        hay: [
            &["Rosa Mas", "600000011"],
            &["Pau Sala", "600000012"],
            &["Mar Pons", "600000013"],
        ],
        nuevo: &["Unai Gil", "600000014"],
        cambiado: &["Rosa Mas Vila", "600000011"],
        aparte: true,
        parecido: false,
        clave: false,
    },
    Tipo {
        nombre: "clientes de una misma empresa y teléfono",
        kind: Kind::Clients,
        columnas: &["nombre", "empresa", "telefono"],
        campos: FICHA,
        hay: [
            &["Rosa Mas", "Taller Vila S.L.", "910000001"],
            &["Pau Sala", "Taller Vila S.L.", "910000001"],
            &["Mar Pons", "Taller Vila S.L.", "910000001"],
        ],
        nuevo: &["Unai Gil", "Taller Vila S.L.", "910000001"],
        cambiado: &["Rosa Mas Vila", "Taller Vila S.L.", "910000001"],
        aparte: true,
        parecido: true,
        clave: false,
    },
    Tipo {
        nombre: "clientes con su empresa",
        kind: Kind::Clients,
        columnas: &["nombre", "empresa"],
        campos: FICHA,
        hay: [
            &["Rosa Mas", "Mas S.L."],
            &["Pau Sala", "Sala S.L."],
            &["Mar Pons", "Mas S.L."],
        ],
        nuevo: &["Unai Gil", "Mas S.L."],
        cambiado: &["Rosa Mas Vila", "Mas S.L."],
        aparte: true,
        parecido: false,
        clave: false,
    },
    Tipo {
        nombre: "empresas con su NIF",
        kind: Kind::Clients,
        columnas: &["nombre", "nif", "telefono"],
        campos: FICHA,
        hay: [
            &["Construcciones Pérez SL", "B10000370", "910000001"],
            &["Vila Obras SL", "B12345674", "910000002"],
            &["Ana Gil", "10000001S", "910000003"],
        ],
        nuevo: &["Mora Transportes SL", "10000009T", "910000004"],
        cambiado: &["Construcciones Pérez e Hijos SL", "B10000370", "910000001"],
        aparte: true,
        parecido: false,
        clave: false,
    },
    Tipo {
        nombre: "oportunidades",
        kind: Kind::Deals,
        columnas: &["nombre", "cliente", "importe", "cierre"],
        campos: &["name", "amount", "close"],
        hay: [
            &["Web", "Propia", "1000", ""],
            &["Tienda", "Secreta", "2000", "01/05/2030"],
            &["SEO", "Propia", "300", ""],
        ],
        nuevo: &["Logo", "Propia", "99", ""],
        cambiado: &["Web nueva", "Propia", "1000", ""],
        aparte: false,
        parecido: false,
        clave: false,
    },
    Tipo {
        nombre: "productos",
        kind: Kind::Products,
        columnas: &["referencia", "nombre", "precio"],
        campos: &["reference", "name", "unit"],
        hay: [
            &["R-1", "Silla", "10"],
            &["R-2", "Mesa", "20"],
            &["R-3", "Banco", "30"],
        ],
        nuevo: &["R-9", "Alfombra", "40"],
        cambiado: &["R-1", "Silla de roble", "10"],
        aparte: false,
        parecido: false,
        clave: true,
    },
    Tipo {
        nombre: "productos sin referencia",
        kind: Kind::Products,
        columnas: &["nombre", "precio"],
        campos: &["name", "unit"],
        hay: [
            &["Hora de taller", "40"],
            &["Desplazamiento", "20"],
            &["Montaje", "30"],
        ],
        nuevo: &["Alquiler de grúa", "300"],
        cambiado: &["Hora de mecánico", "40"],
        aparte: false,
        parecido: false,
        clave: false,
    },
    Tipo {
        nombre: "facturas",
        kind: Kind::Invoices,
        columnas: &["numero", "cliente", "emision", "total"],
        campos: &["number", "name", "date", "total"],
        hay: [
            &["F-10", "Propia", "2030-01-10", "100"],
            &["F-11", "Secreta", "2030-01-11", "200"],
            &["F-12", "Propia", "2030-01-12", "300"],
        ],
        nuevo: &["F-13", "Propia", "2030-01-13", "400"],
        cambiado: &["F-90", "Propia", "2030-01-10", "100"],
        aparte: false,
        parecido: false,
        clave: true,
    },
    Tipo {
        nombre: "facturas iguales de un cliente",
        kind: Kind::Invoices,
        columnas: &["numero", "cliente", "emision", "total"],
        campos: &["number", "name", "date", "total"],
        hay: [
            &["F-10", "Propia", "2030-01-10", "100"],
            &["F-11", "Propia", "2030-01-10", "100"],
            &["F-12", "Propia", "2030-01-10", "100"],
        ],
        nuevo: &["F-13", "Secreta", "2030-01-13", "400"],
        cambiado: &["F-90", "Propia", "2030-01-10", "100"],
        aparte: false,
        parecido: false,
        clave: true,
    },
    Tipo {
        nombre: "proyectos",
        kind: Kind::Projects,
        columnas: &["proyecto", "cliente"],
        campos: &[],
        hay: [&["Cocina", "Propia"], &["Baño", "Secreta"], &["Garaje", ""]],
        nuevo: &["Jardín", "Propia"],
        cambiado: &["Cocina grande", "Propia"],
        aparte: true,
        parecido: false,
        clave: false,
    },
];
type Fila = Vec<&'static str>;
fn fila(ext: &'static str, datos: &[&'static str]) -> Fila {
    [&[ext], datos].concat()
}
/// Las opciones de la revisión con las que se prueba cada caso.
#[derive(Clone, Copy, Debug)]
struct Opciones {
    /// Con los duplicados seguros.
    dup: Action,
    /// Con los que solo se parecen.
    weak: Action,
    /// «Cada registro tiene su propio ID externo».
    casilla: bool,
    /// Además se pide, fila a fila, crearlas todas.
    aparte: bool,
}
impl Opciones {
    fn todas() -> impl Iterator<Item = Opciones> {
        let dups = [Action::Skip, Action::Fill, Action::Update];
        (0..24).map(move |i| Opciones {
            dup: dups[i % 3],
            weak: if i / 3 % 2 == 0 {
                Action::Review
            } else {
                Action::Create
            },
            casilla: i / 6 % 2 == 1,
            aparte: i / 12 == 1,
        })
    }
}
impl Tipo {
    /// Un CRM con los clientes que se citan y estas filas por importar.
    fn caso(&self, filas: &[Fila]) -> Caso {
        let columnas = fila("id_externo", self.columnas);
        let filas: Vec<&[&'static str]> = [&columnas]
            .into_iter()
            .chain(filas)
            .map(|f| &f[..])
            .collect();
        let fichas = match self.kind {
            Kind::Clients | Kind::Products => vec![],
            _ => dos().map(sin_ventas).to_vec(),
        };
        Caso::new(self.kind, &fichas, &filas)
    }
    /// Lo mismo, con los registros de `antes` ya importados.
    fn con(&self, antes: &[Fila], filas: &[Fila]) -> Caso {
        let mut caso = self.caso(antes);
        caso.input.policy.weak = Action::Create;
        self.importa(&caso);
        let otro = self.caso(filas);
        std::fs::copy(&otro.input.rows, &caso.input.rows).unwrap();
        caso.input.policy.weak = Action::Review;
        caso
    }
    /// Comprueba el archivo y lo guarda. Devuelve el estado de cada fila: «NUD».
    fn importa(&self, caso: &Caso) -> String {
        let ana = Principal::owner("ana");
        let (a, rows) = caso.comprobar(&ana);
        if a.counts.importable() {
            caso.guardar(&ana, &a).unwrap();
        }
        rows.iter().map(|r| r.s.to_string()).collect()
    }
    /// Identificador externo de cada registro y lo que lo distingue, con las columnas del archivo.
    fn registros(&self, caso: &Caso) -> Vec<(String, String)> {
        let quien = |id: u64| ["", "Propia", "Secreta"][id as usize].to_owned();
        let fila = |ext: &str, datos: &[String]| (ext.to_owned(), datos.join("|"));
        match self.kind {
            Kind::Clients => {
                let ficha = |c: Contact| {
                    let telefono = values::phone_key(&c.phone);
                    fila(
                        &c.profile.ext,
                        &[c.name, c.company, c.email, telefono, c.profile.tax],
                    )
                };
                caso.fichas().into_iter().map(ficha).collect()
            }
            Kind::Products => {
                let datos =
                    |(r, n, u, e): (String, String, i64, String)| fila(&e, &[r, n, u.to_string()]);
                productos(caso).into_iter().map(datos).collect()
            }
            Kind::Deals => {
                let ventas = caso
                    .fichas()
                    .into_iter()
                    .flat_map(|c| c.deals.into_iter().map(move |d| (c.id, d)));
                ventas
                    .map(|(id, d)| {
                        fila(&d.ext, &[d.name, quien(id), d.amount.to_string(), d.close])
                    })
                    .collect()
            }
            Kind::Invoices => {
                let lista: Vec<Past> = records::list(&caso.db, records::PAST).unwrap();
                lista
                    .into_iter()
                    .map(|p| fila(&p.ext, &[p.number, p.name, p.date, p.total.to_string()]))
                    .collect()
            }
            Kind::Projects => {
                let s = caso.ajustes();
                let hojas = s.projects().iter().map(|(k, p)| p.sheet(k));
                hojas
                    .map(|h| fila(&h.ext, &[h.title, quien(h.client)]))
                    .collect()
            }
        }
    }
    /// Los tres que ya están, con estos códigos.
    fn tres(&self, codigos: [&'static str; 3]) -> Vec<Fila> {
        codigos
            .iter()
            .zip(self.hay)
            .map(|(c, datos)| fila(c, datos))
            .collect()
    }
    /// Importa `filas` sobre los tres con todas las opciones. Los estados han de ser los que diga `espera`, los que
    /// había quedan igual salvo que se actualicen, y ninguno se repite.
    fn prueba(
        &self,
        que: &str,
        antes: &[Fila],
        filas: &[Fila],
        espera: impl Fn(Opciones) -> String,
    ) {
        // Si no se ha guardado nada, el CRM sirve para la siguiente.
        let mut intacto = None;
        for op in Opciones::todas() {
            let mut caso = intacto.take().unwrap_or_else(|| self.con(antes, filas));
            let habia = self.registros(&caso);
            caso.input.policy.dup = op.dup;
            caso.input.policy.weak = op.weak;
            caso.input.policy.own_ids = op.casilla;
            caso.input.policy.update = self.campos.iter().map(|c| (*c).to_owned()).collect();
            let todas = (2..2 + filas.len() as u32).filter(|_| op.aparte);
            caso.input.decisions = todas.map(|n| (n, Action::Create)).collect();
            let donde = format!("{}, {que}, {op:?}", self.nombre);
            let salen = self.importa(&caso);
            assert_eq!(salen, espera(op), "{donde}");
            let quedan = self.registros(&caso);
            let nuevas = salen.matches('N').count();
            assert_eq!(quedan.len(), habia.len() + nuevas, "{donde}: {quedan:?}");
            if !salen.contains('U') {
                assert!(
                    habia.iter().all(|r| quedan.contains(r)),
                    "{donde}: {quedan:?}"
                );
            }
            // Sin una clave propia, si se pide se crea aparte uno igual con otro código.
            let pedidas = !self.clave && (op.aparte || op.weak == NUEVAS);
            let mut datos: Vec<&String> = quedan.iter().map(|r| &r.1).collect();
            datos.truncate(if pedidas { 0 } else { datos.len() });
            let mut codigos: Vec<&String> = quedan
                .iter()
                .map(|r| &r.0)
                .filter(|e| !e.is_empty())
                .collect();
            for lista in [&mut datos, &mut codigos] {
                let todos = lista.len();
                lista.sort();
                lista.dedup();
                assert_eq!(lista.len(), todos, "{donde}: {quedan:?}");
            }
            if quedan == habia {
                intacto = Some(caso)
            }
        }
    }
}
/// Lo que pasa con una fila que es, sin duda, de un registro, si trae algo distinto.
fn segura(op: Opciones) -> String {
    match op.dup {
        Action::Update => "U",
        _ => "D",
    }
    .into()
}
/// Y si está por decidir.
fn dudosa(op: Opciones) -> String {
    match op.weak {
        Action::Create => "N",
        _ if op.aparte => "N",
        _ => "R",
    }
    .into()
}
/// Lo que pasa con una fila igual a un registro que lleva otro código: es él solo si tiene una clave propia.
fn recodificada(tipo: &Tipo, op: Opciones) -> String {
    match tipo.clave {
        true => "D".into(),
        false => dudosa(op),
    }
}
/// Y con una nueva.
fn nueva(tipo: &Tipo, op: Opciones) -> String {
    if tipo.parecido {
        dudosa(op)
    } else {
        "N".into()
    }
}

#[test]
fn una_fila_identica_es_su_registro_si_su_codigo_no_lo_desmiente() {
    for tipo in &TIPOS {
        let hay = tipo.tres(["1", "2", "3"]);
        for (que, codigo) in [("con el suyo", "2"), ("sin código", "")] {
            tipo.prueba(que, &hay, &[fila(codigo, tipo.hay[1])], |_| "D".into());
        }
        for (que, codigo) in [("con otro código", "9"), ("con el de otro", "1")] {
            let filas = [fila(codigo, tipo.hay[1])];
            tipo.prueba(que, &hay, &filas, |op| recodificada(tipo, op));
        }
    }
}
#[test]
fn una_fila_nueva_con_el_codigo_de_un_registro_se_decide_y_la_casilla_lo_resuelve() {
    for tipo in &TIPOS {
        let hay = tipo.tres(["1", "2", "3"]);
        tipo.prueba(
            "nueva con código ajeno",
            &hay,
            &[fila("2", tipo.nuevo)],
            |op| {
                // A una persona reconocida se la puede crear aparte, si se pide.
                let clientes = tipo.kind == Kind::Clients;
                match op.casilla {
                    true if op.aparte && clientes => "N".into(),
                    true if tipo.kind == Kind::Projects => "D".into(),
                    true => segura(op),
                    false => dudosa(op),
                }
            },
        );
        tipo.prueba("nueva", &hay, &[fila("9", tipo.nuevo)], |op| {
            nueva(tipo, op)
        });
    }
}
#[test]
fn con_solo_el_nombre_o_el_numero_cambiado_es_el_del_codigo() {
    for tipo in &TIPOS {
        let hay = tipo.tres(["1", "2", "3"]);
        tipo.prueba(
            "cambiada",
            &hay,
            &[fila("1", tipo.cambiado)],
            |op| match tipo.kind {
                // Al importar no se actualizan: con otro nombre se decide.
                Kind::Projects if op.casilla => "D".into(),
                // Y con otro número también puede ser otra factura del mismo cliente, día e importe.
                Kind::Projects => dudosa(op),
                Kind::Invoices if !op.casilla => dudosa(op),
                _ if op.aparte && tipo.aparte => "N".into(),
                _ => segura(op),
            },
        );
    }
}
#[test]
fn en_un_listado_que_crece_con_numeros_de_linea_solo_entra_lo_nuevo() {
    for tipo in &TIPOS {
        let hay = tipo.tres(["1", "2", "3"]);
        // Una fila nueva arriba y todos los códigos corridos. También al revés, y sin una que se ha borrado.
        let mut crece = tipo.tres(["2", "3", "4"]);
        crece.insert(0, fila("1", tipo.nuevo));
        tipo.prueba("arriba", &hay, &crece, |op| nueva(tipo, op) + "DDD");
        let mut vuelta = tipo.tres(["4", "3", "2"]);
        vuelta.reverse();
        vuelta.push(fila("1", tipo.nuevo));
        tipo.prueba("del revés", &hay, &vuelta, |op| {
            "DDD".to_owned() + &nueva(tipo, op)
        });
        tipo.prueba(
            "borrada",
            &hay,
            &[fila("1", tipo.hay[1]), fila("2", tipo.hay[2])],
            |_| "DD".into(),
        );
    }
}
#[test]
fn un_codigo_que_comparten_varios_no_dice_de_quien_es_la_fila() {
    for tipo in &TIPOS {
        let hay = tipo.tres(["Z", "Z", "Z"]);
        let mut crece = hay.clone();
        crece.push(fila("Z", tipo.nuevo));
        tipo.prueba("crece", &hay, &crece, |op| {
            "DDD".to_owned() + &nueva(tipo, op)
        });
        tipo.prueba("la segunda", &hay, &hay[1..2], |_| "D".into());
        // En un CRM vacío, el segundo no es el primero: ni con la casilla.
        for casilla in [false, true] {
            let mut caso = tipo.caso(&hay);
            caso.input.policy.own_ids = casilla;
            let (_, rows) = caso.comprobar(&Principal::owner("ana"));
            let salen: String = rows.iter().map(|r| r.s.to_string()).collect();
            assert_eq!(salen, "NNN", "{}", tipo.nombre);
            assert!(!rows.iter().flat_map(|r| &r.dup).any(|d| d.settles));
            caso.input.policy.weak = Action::Create;
            assert_eq!(tipo.importa(&caso), "NNN", "{}", tipo.nombre);
        }
    }
}
#[test]
fn un_archivo_repetido_no_crea_nada_dos_veces() {
    for tipo in &TIPOS {
        let hay = tipo.tres(["1", "2", "3"]);
        // Las repetidas, con su código, con otro o sin él. En los proyectos, sus filas se juntan. Con otro código,
        // sin una clave propia, son otros.
        for codigos in [
            ["1", "2", "3"],
            ["4", "5", "6"],
            ["", "", ""],
            ["2", "3", "1"],
        ] {
            let doble = [hay.clone(), tipo.tres(codigos)].concat();
            let otros = ["4", "2"].contains(&codigos[0]) && !tipo.clave;
            for op in Opciones::todas() {
                let mut caso = tipo.caso(&doble);
                caso.input.policy.dup = op.dup;
                caso.input.policy.weak = op.weak;
                caso.input.policy.own_ids = op.casilla;
                if op.aparte {
                    caso.input.decisions = (2..8).map(|n| (n, Action::Create)).collect()
                }
                let donde = format!("{}, {codigos:?}, {op:?}", tipo.nombre);
                let salen = tipo.importa(&caso);
                let juntas = tipo.kind == Kind::Projects;
                let nuevas = juntas || otros;
                assert_eq!(salen, if nuevas { "NNNNNN" } else { "NNNDDD" }, "{donde}");
                let quedan = if otros { 6 } else { 3 };
                assert_eq!(tipo.registros(&caso).len(), quedan, "{donde}");
            }
            // Las que ya están se reconocen, y las otras pueden ser otros.
            tipo.prueba("otra vez", &hay, &doble, |op| match otros {
                true => "DDD".to_owned() + &dudosa(op).repeat(3),
                false => "DDDDDD".into(),
            });
        }
    }
}
/// Los estados de las filas, con lo que se elija para las seguras y para las parecidas.
fn estados(caso: &mut Caso, dup: Action, weak: Action, casilla: bool) -> String {
    (caso.input.policy.dup, caso.input.policy.weak) = (dup, weak);
    caso.input.policy.own_ids = casilla;
    let (_, rows) = caso.comprobar(&Principal::owner("ana"));
    rows.iter().map(|r| r.s.to_string()).collect()
}
const NUEVAS: Action = Action::Create;
#[test]
fn la_casilla_no_cambia_una_factura_por_otra() {
    // Los códigos son números de línea, y se ha marcado la casilla.
    let hoja = |filas: &[&[&'static str]]| filas.iter().map(|f| f.to_vec()).collect::<Vec<_>>();
    let tipo = &TIPOS[9];
    let hay = hoja(&[
        &["1", "F-12", "Secreta", "2030-01-12", "300"],
        &["2", "F-11", "Propia", "2030-01-11", "200"],
        &["3", "F-10", "Zeta", "2030-01-10", "100"],
    ]);
    let llegan = hoja(&[
        &["1", "F-13", "Secreta", "2030-01-13", "400"],
        &["2", "F-12", "Secreta", "2030-01-12", "300"],
        &["3", "F-11", "Propia", "2030-01-11", "250"],
        &["4", "F-10", "Zeta", "2030-01-10", "100"],
    ]);
    let mut caso = tipo.con(&hay, &llegan);
    caso.input.policy.update = tipo.campos.iter().map(|c| (*c).to_owned()).collect();
    for casilla in [false, true] {
        assert_eq!(
            estados(&mut caso, Action::Update, Action::Review, casilla),
            "NDUD"
        );
    }
    tipo.importa(&caso);
    let ahora = |ext: &str, datos: &str| (ext.to_owned(), datos.to_owned());
    assert_eq!(
        tipo.registros(&caso),
        [
            ahora("1", "F-12|Secreta|2030-01-12|30000"),
            ahora("2", "F-11|Propia|2030-01-11|25000"),
            ahora("3", "F-10|Zeta|2030-01-10|10000"),
            ahora("", "F-13|Secreta|2030-01-13|40000"),
        ]
    );
}
#[test]
fn un_codigo_repetido_por_parejas_no_las_junta_ni_con_la_casilla() {
    let columnas: &[&'static str] = &["id_externo", "nombre", "telefono"];
    let filas: &[&[&'static str]] = &[
        columnas,
        &["Z1", "Rosa Mas", "600000011"],
        &["Z1", "Pau Sala", "600000012"],
        &["Z2", "Mar Pons", "600000013"],
        &["Z2", "Pol Vidal", "600000014"],
    ];
    let mut caso = Caso::new(Kind::Clients, &[], filas);
    for casilla in [false, true] {
        for weak in [Action::Review, NUEVAS] {
            assert_eq!(estados(&mut caso, Action::Skip, weak, casilla), "NNNN");
        }
        // Y se avisa de que el código ya es de la otra.
        let (_, rows) = caso.comprobar(&Principal::owner("ana"));
        let aviso = "El identificador externo de esta fila ya lo usa la fila 2 de este archivo y no se guardará.";
        assert_eq!(avisos(&rows[1]), [aviso]);
        assert!(rows.iter().all(|r| r.dup.is_none()));
    }
}
#[test]
fn el_nif_y_el_nombre_pesan_mas_que_el_codigo_de_otra_ficha() {
    let ana = Principal::owner("ana");
    let columnas: &[&'static str] = &["id_externo", "nombre", "nif", "telefono"];
    let ficha = |id: u64, name: &str, tax: &str, de: &str| Contact {
        id,
        name: name.into(),
        assigned: de.into(),
        profile: crate::contacts::Profile {
            tax: tax.into(),
            ext: id.to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    const CIF: &str = "B10000370";
    let hay = [
        ficha(1, "Ana Gil", "", "luis"),
        ficha(2, "Vila Obras SL", CIF, "rosa"),
    ];
    let vila: &[&'static str] = &["1", "Vila Obras SL", CIF, "600555555"];
    let mut caso = Caso::new(Kind::Clients, &hay, &[columnas, vila]);
    for (weak, espera) in [(Action::Review, "R"), (NUEVAS, "N")] {
        // El código la contradice: se decide, y es con ella y no con la que lo lleva.
        assert_eq!(estados(&mut caso, Action::Update, weak, false), espera);
        let (_, rows) = caso.comprobar(&ana);
        let dup = rows[0].dup.as_ref().unwrap();
        assert_eq!(dup.id, "2");
        assert!(dup.but.ends_with("el identificador externo"));
    }
    // Otra persona con ese NIF y el código de Ana: se decide, y si se crea, se avisa.
    let marc: &[&'static str] = &["1", "Marc Pi", CIF, "600555555"];
    let mut caso = Caso::new(Kind::Clients, &hay, &[columnas, marc]);
    assert_eq!(
        estados(&mut caso, Action::Update, Action::Review, false),
        "R"
    );
    assert_eq!(estados(&mut caso, Action::Update, NUEVAS, false), "N");
    assert!(avisos(&caso.comprobar(&ana).1[0]).contains(&NIF_COMPARTIDO));
    // Si la del NIF no la ve, ni se dice ni se crea otra con él.
    for fila in [vila, marc] {
        let mut caso = Caso::new(Kind::Clients, &hay, &[columnas, fila]);
        caso.input.policy.weak = NUEVAS;
        caso.input.decisions.insert(2, NUEVAS);
        omitida(&caso.comprobar(&comercial()).1[0], HIDDEN);
    }
    // El mismo código y el mismo NIF, con el nombre ampliado y otro correo: es la misma. Sin el código, se decide.
    let columnas: &[&'static str] = &["id_externo", "nombre", "nif", "email"];
    let mut perez = [ficha(1, "Construcciones Pérez SL", CIF, "")];
    perez[0].email = "obra@example.org".into();
    for (codigo, espera) in [("1", "U"), ("", "R"), ("9", "R")] {
        let fila = [
            codigo,
            "Construcciones Pérez e Hijos SL",
            CIF,
            "nuevo@example.org",
        ];
        let mut caso = Caso::new(Kind::Clients, &perez, &[columnas, &fila]);
        caso.input.policy.update = vec!["name".into()];
        assert_eq!(
            estados(&mut caso, Action::Update, Action::Review, false),
            espera,
            "{codigo}"
        );
    }
}
#[test]
fn las_personas_de_una_empresa_no_son_su_ficha_aunque_lleven_su_codigo() {
    let columnas: &[&'static str] = &["id_externo", "nombre", "empresa", "email", "telefono"];
    let empresa = Contact {
        id: 1,
        name: "T-Vila SL".into(),
        profile: crate::contacts::Profile {
            ext: "430001".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let filas: &[&[&'static str]] = &[
        columnas,
        &[
            "430001",
            "Pedro Gil",
            "T-Vila SL",
            "pedro@example.org",
            "600000021",
        ],
        &[
            "430001",
            "Eva Mas",
            "T-Vila SL",
            "eva@example.org",
            "600000022",
        ],
    ];
    for n in [2, 3] {
        let mut caso = Caso::new(Kind::Clients, std::slice::from_ref(&empresa), &filas[..n]);
        caso.input.policy.update = vec!["name".into()];
        for dup in [Action::Skip, Action::Update] {
            assert_eq!(
                estados(&mut caso, dup, Action::Review, false),
                "RR"[..n - 1]
            );
            assert_eq!(estados(&mut caso, dup, NUEVAS, false), "NN"[..n - 1]);
        }
    }
    // Ni al revés: la fila de la empresa no es la ficha de una persona suya que ya es otra fila.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["430001", "Pedro Gil", "T-Vila SL", "pedro@example.org", ""],
        &["430001", "T-Vila SL", "", "", ""],
    ];
    let mut pedro = empresa.clone();
    (pedro.name, pedro.company) = ("Pedro Gil".into(), "T-Vila SL".into());
    pedro.email = "pedro@example.org".into();
    for (n, espera) in [(3, "DN"), (2, "D")] {
        let mut caso = Caso::new(Kind::Clients, std::slice::from_ref(&pedro), &filas[..n]);
        caso.input.policy.update = vec!["name".into()];
        assert_eq!(
            estados(&mut caso, Action::Update, Action::Review, false),
            espera
        );
    }
    let mut caso = Caso::new(Kind::Clients, &[pedro], &[columnas, filas[2]]);
    caso.input.policy.update = vec!["name".into()];
    assert_eq!(
        estados(&mut caso, Action::Update, Action::Review, false),
        "U"
    );
    // La fila que solo trae la empresa sí es la suya.
    let filas: &[&[&'static str]] = &[
        columnas,
        &["430001", "", "T-Vila, S.L.", "v@example.org", ""],
    ];
    let mut caso = Caso::new(Kind::Clients, &[empresa], filas);
    assert_eq!(estados(&mut caso, Action::Fill, Action::Review, false), "U");
}
#[test]
fn otra_oportunidad_u_otro_producto_con_un_codigo_que_ya_esta_no_lo_cambia() {
    // El código es el del cliente, y su ficha no lo tiene.
    let mut fichas = dos().map(sin_ventas);
    fichas[0].deals = vec![Deal {
        id: 1,
        name: "Web".into(),
        amount: 100_000,
        ext: "430001".into(),
        ..Default::default()
    }];
    let filas: &[&[&'static str]] = &[
        &["id_externo", "nombre", "cliente", "importe"],
        &["430001", "Campaña de verano", "Propia", "350"],
    ];
    let mut caso = Caso::new(Kind::Deals, &fichas, filas);
    caso.input.policy.update = vec!["name".into(), "amount".into()];
    assert_eq!(
        estados(&mut caso, Action::Update, Action::Review, false),
        "R"
    );
    assert_eq!(estados(&mut caso, Action::Update, NUEVAS, false), "N");
    // El código es el de la familia, y la fila no trae referencia. Tenga o no referencia el que lo lleva.
    for referencia in ["", "HT-1"] {
        let taller = serde_json::json!({"id": 1, "name": "Hora de taller", "unit": 4_000, "rate": 21, "active": true, "reference": referencia, "ext": "7", "detail": "Mano de obra"});
        for (fila, espera) in [
            (["", "Alquiler de grúa", "300", "7", ""], "R"),
            (["", "Alquiler de grúa", "300", "7", "Con conductor"], "R"),
            (["", "Alquiler de grúa", "40", "7", "Con conductor"], "R"),
            (["", "Hora de mecánico", "45", "7", "Mano de obra"], "U"),
            (["", "Hora de mecánico", "40", "7", ""], "U"),
            (["", "Hora de taller", "45", "7", ""], "U"),
        ] {
            let columnas: &[&'static str] = &[
                "referencia",
                "nombre",
                "precio",
                "id_externo",
                "descripcion",
            ];
            let mut caso = Caso::new(Kind::Products, &[], &[columnas, &fila]);
            caso.toca(sales::PRODUCTS, 1, &taller, |_| {});
            caso.input.policy.update = vec!["name".into(), "unit".into()];
            let salen = estados(&mut caso, Action::Update, Action::Review, false);
            assert_eq!(salen, espera, "{referencia} {fila:?}");
        }
    }
}
#[test]
fn dos_que_se_llaman_igual_pueden_ser_distintos() {
    // Un producto sin referencia no cambia de precio por la que se llama igual: puede ser otra talla.
    let tipo = &TIPOS[8];
    let hora = |precio| fila("", &["Hora de taller", precio]);
    for (filas, espera) in [
        (vec![hora("50")], "R"),
        (vec![hora("40"), hora("50")], "DR"),
        (vec![hora("50"), hora("40"), hora("40")], "RDD"),
    ] {
        let mut caso = tipo.con(&[hora("40")], &filas);
        caso.input.policy.update = vec!["unit".into()];
        assert_eq!(
            estados(&mut caso, Action::Update, Action::Review, false),
            espera
        );
        assert_eq!(
            estados(&mut caso, Action::Update, NUEVAS, false),
            espera.replace('R', "N")
        );
    }
    // Ni la que vale lo que valía antes, si el suyo cambia con su código.
    let filas = [
        fila("1", &["Hora de taller", "50"]),
        fila("9", &["Hora de taller", "40"]),
    ];
    let mut caso = tipo.con(&[fila("1", &["Hora de taller", "40"])], &filas);
    caso.input.policy.update = vec!["unit".into()];
    assert_eq!(
        estados(&mut caso, Action::Update, Action::Review, false),
        "UR"
    );
    assert_eq!(estados(&mut caso, Action::Update, NUEVAS, false), "UN");
    // Una ficha con solo el nombre se decide si la fila trae algo que la distinga.
    let ana = Contact {
        id: 1,
        name: "Ana Gil".into(),
        ..Default::default()
    };
    let columnas: &[&'static str] = &["nombre", "direccion", "telefono"];
    for (fila, espera) in [
        (["Ana Gil", "", ""], "D"),
        (["Ana Gil", "Calle Mayor 3", ""], "R"),
        (["Ana Gil", "", "600000099"], "R"),
    ] {
        let mut caso = Caso::new(
            Kind::Clients,
            std::slice::from_ref(&ana),
            &[columnas, &fila],
        );
        assert_eq!(
            estados(&mut caso, Action::Update, Action::Review, false),
            espera,
            "{fila:?}"
        );
    }
}
#[test]
fn un_registro_que_ya_es_otra_fila_no_cambia_por_la_que_repite_solo_su_clave() {
    // La primera es igual que la que ya está, y la segunda tiene su número, su referencia, su nombre o su NIF.
    for (tipo, otra) in [
        (6, &["Web", "Propia", "350", "01/01/2031"][..]),
        (7, &["R-1", "Banqueta", "15"]),
        (9, &["F-10", "Secreta", "2030-02-10", "900"]),
    ] {
        let tipo = &TIPOS[tipo];
        let hay = tipo.tres(["1", "2", "3"]);
        // Si no repite una clave que solo puede tener uno, se puede crear aparte. Un producto entra sin su referencia.
        let aparte = |op| match tipo.kind {
            Kind::Invoices => "R".into(),
            _ => dudosa(op),
        };
        for codigo in ["9", ""] {
            let filas = [fila(codigo, otra), hay[0].clone()];
            tipo.prueba("repite la clave", &hay, &filas, |op| aparte(op) + "D");
            let (_, rows) = tipo.con(&hay, &filas).comprobar(&Principal::owner("ana"));
            let encaja =
                "La fila 3 de este archivo encaja mejor con ese registro: esta no lo cambiará.";
            assert!(avisos(&rows[0]).contains(&encaja), "{}", tipo.nombre);
        }
        // Con el código de otro puede ser ese otro, y con el suyo es él.
        let filas = [hay[0].clone(), fila("2", otra)];
        tipo.prueba("con el código de otro", &hay, &filas, |op| {
            "D".to_owned() + &aparte(op)
        });
    }
    let empresas = &TIPOS[5];
    let hay = empresas.tres(["1", "2", "3"]);
    let filas = [
        hay[1].clone(),
        fila("9", &["Marc Pi", "B12345674", "600000077"]),
    ];
    empresas.prueba("repite el NIF", &hay, &filas, |op| {
        "D".to_owned() + &dudosa(op)
    });
    // Dos personas que se llaman igual, con el mismo teléfono y otro correo.
    let clientes = &TIPOS[1];
    let hay = clientes.tres(["1", "2", "3"]);
    let otra = fila(
        "9",
        &["Pau Sala", "Sala S.L.", "otro@example.org", "600000012"],
    );
    clientes.prueba(
        "con otro correo",
        &hay,
        &[hay[1].clone(), otra.clone()],
        |op| "D".to_owned() + &dudosa(op),
    );
    let mut caso = clientes.con(&hay, &[otra]);
    caso.input.policy.update = vec!["email".into()];
    assert_eq!(
        estados(&mut caso, Action::Update, Action::Review, false),
        "R"
    );
    // Con el correo de una ficha y otro nombre, no consta que sea ella ni que las demás no lo sean.
    let intruso = fila("", &["Otro Nombre", "", "pau@example.org", ""]);
    let codigo = fila("2", &["Nadie Conocido", "", "", ""]);
    clientes.prueba("solo el correo", &hay, &[intruso, codigo], |op| {
        dudosa(op)
            + &match op.casilla {
                true if op.aparte => "N".into(),
                true => segura(op),
                false => dudosa(op),
            }
    });
    // Si la que lo es se excluye, vale la otra.
    let mut caso = TIPOS[9].con(
        &TIPOS[9].tres(["1", "2", "3"]),
        &[
            fila("1", TIPOS[9].hay[0]),
            fila("1", &["F-10", "Secreta", "2030-02-10", "900"]),
        ],
    );
    caso.input.excluded.insert(2);
    caso.input.policy.update = vec!["total".into()];
    assert_eq!(
        estados(&mut caso, Action::Update, Action::Review, false),
        "XU"
    );
}
