//! Casos reales de archivos que se importan mal si se decide de más: cada uno, con su nombre.
use super::*;

type Filas = &'static [&'static [&'static str]];
/// Un archivo con lo que ya había y lo que tiene que pasar con cada fila, si los duplicados se actualizan y los
/// parecidos se revisan.
struct Archivo {
    que: &'static str,
    kind: Kind,
    /// Lo que ya se importó de un archivo con las mismas columnas.
    antes: Filas,
    /// Los encabezados y las filas.
    filas: Filas,
    espera: &'static str,
}
const CORREO: &[&str] = &["id_externo", "nombre", "email", "telefono"];
const SITIO: &[&str] = &["id_externo", "nombre", "direccion", "ciudad"];
const PRODUCTO: &[&str] = &["id_externo", "nombre", "precio", "descripcion"];
const VENTA: &[&str] = &[
    "id_externo",
    "nombre",
    "cliente",
    "importe",
    "cierre",
    "estado",
];
const FACTURA: &[&str] = &[
    "id_externo",
    "serie",
    "numero",
    "cliente",
    "emision",
    "total",
];
const PROYECTO: &[&str] = &["id_externo", "proyecto", "cliente", "inicio", "presupuesto"];
const NIF_TEL: &[&str] = &["id_externo", "nombre", "empresa", "nif", "telefono"];

impl Archivo {
    fn caso(&self) -> Caso {
        let fichas = match self.kind {
            Kind::Clients | Kind::Products => vec![],
            _ => dos().map(sin_ventas).to_vec(),
        };
        let antes: Vec<&[&'static str]> = [self.filas[0]]
            .into_iter()
            .chain(self.antes.iter().copied())
            .collect();
        let mut caso = Caso::new(self.kind, &fichas, &antes);
        caso.input.policy.weak = Action::Create;
        importa(&caso);
        let otro = Caso::new(self.kind, &[], self.filas);
        std::fs::copy(&otro.input.rows, &caso.input.rows).unwrap();
        let campos = [
            "ext",
            "name",
            "company",
            "email",
            "phone",
            "tax",
            "address",
            "city",
            "reference",
            "unit",
            "detail",
            "amount",
            "close",
            "status",
            "number",
            "series",
            "date",
            "total",
            "stage",
            "state",
            "paid",
        ];
        caso.input.policy.dup = Action::Update;
        caso.input.policy.weak = Action::Review;
        caso.input.policy.update = campos.map(str::to_owned).to_vec();
        caso
    }
}
fn importa(caso: &Caso) -> Vec<Review> {
    let ana = Principal::owner("ana");
    let (a, filas) = caso.comprobar(&ana);
    if a.counts.importable() {
        caso.guardar(&ana, &a).unwrap();
    }
    filas
}
fn letras(filas: &[Review]) -> String {
    filas.iter().map(|r| r.s.to_string()).collect()
}
/// Cuántos registros hay de este tipo.
fn cuantos(caso: &Caso) -> usize {
    let fichas = || caso.fichas().into_iter();
    match caso.input.kind {
        Kind::Clients => fichas().count(),
        Kind::Products => productos(caso).len(),
        Kind::Deals => fichas().map(|c| c.deals.len()).sum(),
        Kind::Invoices => records::list::<Past>(&caso.db, records::PAST)
            .unwrap_or_default()
            .len(),
        Kind::Projects => caso.ajustes().projects().len(),
    }
}
/// Comprueba cada archivo y, si se crea algo, que importarlo otra vez no cambia nada.
fn prueba(archivos: &[Archivo]) {
    for a in archivos {
        let caso = a.caso();
        let habia = cuantos(&caso);
        let salen = letras(&importa(&caso));
        assert_eq!(salen, a.espera, "{}", a.que);
        let hay = habia + salen.matches('N').count();
        assert_eq!(cuantos(&caso), hay, "{}", a.que);
        let otra = letras(&importa(&caso));
        assert!(!otra.contains(['N', 'U']), "{}, otra vez: {otra}", a.que);
        if !salen.contains('R') {
            assert_eq!(otra, "D".repeat(otra.len()), "{}, otra vez", a.que);
        }
        assert_eq!(cuantos(&caso), hay, "{}, otra vez", a.que);
    }
}

#[test]
fn dos_que_se_llaman_igual_en_el_archivo_entran_los_dos() {
    let clientes = |que, filas, espera| Archivo {
        que,
        kind: Kind::Clients,
        antes: &[],
        filas,
        espera,
    };
    prueba(&[
        clientes(
            "tres bares, dos con el mismo nombre",
            &[
                SITIO,
                &["101", "Bar Paco", "C/ Mayor 1", "Madrid"],
                &["102", "Bar Paco", "Av. del Mar 7", "Málaga"],
                &["103", "Bar Lola", "", ""],
            ],
            "NNN",
        ),
        clientes(
            "padre e hijo con el mismo fijo",
            &[
                CORREO,
                &["11", "Juan García", "padre@example.org", "934000001"],
                &["12", "Juan García", "hijo@example.org", "934000001"],
            ],
            "NN",
        ),
        clientes(
            "padre e hijo con el mismo fijo y sin código",
            &[
                CORREO,
                &["", "Juan García", "padre@example.org", "934000001"],
                &["", "Juan García", "hijo@example.org", "934000001"],
            ],
            "NN",
        ),
        clientes(
            "comunidades con el teléfono de su administrador",
            &[
                &["id_externo", "nombre", "telefono", "direccion"],
                &[
                    "1",
                    "Comunidad de Propietarios",
                    "934000001",
                    "Calle Mayor 1",
                ],
                &[
                    "2",
                    "Comunidad de Propietarios",
                    "934000001",
                    "Calle Mayor 3",
                ],
                &["3", "Comunidad de Propietarios", "934000001", "Calle Sol 8"],
            ],
            "NNN",
        ),
        clientes(
            "una cadena con centralita",
            &[
                &["id_externo", "empresa", "telefono", "ciudad"],
                &["201", "Tintorería Rápida SL", "934000001", "Madrid"],
                &["202", "Tintorería Rápida SL", "934000001", "Toledo"],
            ],
            "NN",
        ),
        clientes(
            "dos departamentos con el mismo nombre",
            &[
                &["nombre", "empresa", "email", "telefono"],
                &["Administración", "Seat S.A.", "a1@example.org", "934000001"],
                &["Administración", "Seat S.A.", "a2@example.org", "934000001"],
            ],
            "NN",
        ),
        clientes(
            "solo el nombre y códigos distintos",
            &[
                &["id_externo", "nombre"],
                &["1", "Juan García"],
                &["2", "Juan García"],
            ],
            "NN",
        ),
        clientes(
            "la que ya está entera en otra, antes o después",
            &[
                CORREO,
                &["", "Juan García", "", ""],
                &["11", "Juan García", "", "934000001"],
                &["", "Juan Garcia", "", "934 00 00 01"],
            ],
            "DND",
        ),
        clientes(
            "dos personas con el correo de la empresa",
            &[
                CORREO,
                &["", "Ana López", "info@example.org", ""],
                &["", "Luis Vila", "info@example.org", ""],
            ],
            "NN",
        ),
        Archivo {
            que: "la misma prenda en tres tallas",
            kind: Kind::Products,
            antes: &[],
            filas: &[
                PRODUCTO,
                &["1", "Camiseta", "10", "Talla M"],
                &["2", "Camiseta", "10", "Talla L"],
                &["3", "Camiseta", "12", "Talla XL"],
                &["4", "Pantalón", "20", ""],
            ],
            espera: "NNNN",
        },
        Archivo {
            que: "tres ventas que se llaman igual",
            kind: Kind::Deals,
            antes: &[],
            filas: &[
                VENTA,
                &["P-1", "Web", "Propia", "1000", "", ""],
                &["P-2", "Web", "Propia", "2000", "", ""],
                &["P-3", "Web", "Propia", "2000", "", ""],
            ],
            espera: "NNN",
        },
        Archivo {
            que: "el mantenimiento de dos años",
            kind: Kind::Projects,
            antes: &[],
            filas: &[
                PROYECTO,
                &[
                    "O-25",
                    "Mantenimiento anual",
                    "Propia",
                    "01/01/2025",
                    "1000",
                ],
                &[
                    "O-26",
                    "Mantenimiento anual",
                    "Propia",
                    "01/01/2026",
                    "1500",
                ],
            ],
            espera: "NN",
        },
        Archivo {
            que: "las fases de una obra con el mismo código",
            kind: Kind::Projects,
            antes: &[],
            filas: &[
                PROYECTO,
                &["O-1", "Fase 1", "Propia", "", ""],
                &["O-1", "Fase 2", "Propia", "", ""],
                &["O-1", "Fase 3", "Propia", "", ""],
            ],
            espera: "NNN",
        },
    ]);
}
#[test]
fn el_que_se_llama_igual_con_otros_datos_no_cambia_al_que_ya_esta() {
    let clientes = |que, antes, filas| Archivo {
        que,
        kind: Kind::Clients,
        antes,
        filas,
        espera: "R",
    };
    let casos = [
        clientes(
            "el hijo con el fijo del padre",
            &[&["", "Juan García", "padre@example.org", "934000001"]],
            &[
                CORREO,
                &["", "Juan García", "hijo@example.org", "934000001"],
            ],
        ),
        clientes(
            "otro bar con el mismo nombre",
            &[&["101", "Bar Paco", "C/ Mayor 1", "Madrid"]],
            &[SITIO, &["102", "Bar Paco", "Av. del Mar 7", "Málaga"]],
        ),
        clientes(
            "otra persona de la misma empresa",
            &[&["77", "Ana López", "Seat", "ana1@example.org", "934000001"]],
            &[
                &["id_externo", "nombre", "empresa", "email", "telefono"],
                &["78", "Ana López", "Seat", "ana2@example.org", "934000001"],
            ],
        ),
        clientes(
            "un teléfono de relleno",
            &[&["1", "María García", "m1@example.org", "934000000"]],
            &[
                CORREO,
                &["2", "María García", "m2@example.org", "934000000"],
            ],
        ),
        clientes(
            "otra persona con el NIF de la empresa",
            &[&["", "Antonio Ruiz", "Ruiz SL", "B10000370", "934000001"]],
            &[NIF_TEL, &["", "Antonia Ruiz", "", "B10000370", "934000001"]],
        ),
        clientes(
            "el correo de la empresa con otro nombre",
            &[&["", "Ana López", "info@example.org", ""]],
            &[CORREO, &["", "Luis Vila", "info@example.org", ""]],
        ),
        Archivo {
            que: "otra talla",
            kind: Kind::Products,
            antes: &[&["1", "Camiseta", "10", "Talla M"]],
            filas: &[PRODUCTO, &["2", "Camiseta", "10", "Talla L"]],
            espera: "R",
        },
        Archivo {
            que: "otra talla con otro precio",
            kind: Kind::Products,
            antes: &[&["1", "Camiseta", "10", "Talla M"]],
            filas: &[PRODUCTO, &["2", "Camiseta", "14", "Talla L"]],
            espera: "R",
        },
        Archivo {
            que: "la renovación de una venta ganada",
            kind: Kind::Deals,
            antes: &[&[
                "P-1",
                "Mantenimiento",
                "Propia",
                "1000",
                "01/02/2025",
                "Ganada",
            ]],
            filas: &[
                VENTA,
                &[
                    "P-2",
                    "Mantenimiento",
                    "Propia",
                    "1200",
                    "01/02/2026",
                    "Abierta",
                ],
            ],
            espera: "R",
        },
        Archivo {
            que: "la renovación de una venta sin código",
            kind: Kind::Deals,
            antes: &[&["", "Mantenimiento", "Propia", "1000", "", "Ganada"]],
            filas: &[
                VENTA,
                &["", "Mantenimiento", "Propia", "1200", "", "Abierta"],
            ],
            espera: "R",
        },
        Archivo {
            que: "el proyecto del año siguiente",
            kind: Kind::Projects,
            antes: &[&[
                "O-25",
                "Mantenimiento anual",
                "Propia",
                "01/01/2025",
                "1000",
            ]],
            filas: &[
                PROYECTO,
                &[
                    "O-26",
                    "Mantenimiento anual",
                    "Propia",
                    "01/01/2026",
                    "1500",
                ],
            ],
            espera: "R",
        },
    ];
    for a in &casos {
        // Se puede crear aparte, con la opción general o fila a fila, y entonces entra uno más.
        let mut caso = a.caso();
        let (_, filas) = caso.comprobar(&Principal::owner("ana"));
        assert!(
            filas[0].can.contains(&Action::Create),
            "{}: {:?}",
            a.que,
            filas[0].can
        );
        caso.input.policy.weak = Action::Create;
        let habia = cuantos(&caso);
        assert_eq!(letras(&importa(&caso)), "N", "{}", a.que);
        assert_eq!(cuantos(&caso), habia + 1, "{}", a.que);
        assert_eq!(letras(&importa(&caso)), "D", "{}, otra vez", a.que);
    }
    prueba(&casos);
}
#[test]
fn una_clave_que_solo_puede_tener_uno_no_se_repite_ni_se_pisa() {
    let facturas = |que, antes, filas, espera| Archivo {
        que,
        kind: Kind::Invoices,
        antes,
        filas,
        espera,
    };
    let casos = [
        facturas(
            "el mismo número sin decir la serie",
            &[&["", "", "1", "Propia", "10/01/2025", "100"]],
            &[FACTURA, &["", "", "1", "Secreta", "20/01/2025", "200"]],
            "R",
        ),
        facturas(
            "la rectificativa con el número de la original",
            &[&["", "", "1", "Propia", "10/01/2025", "100"]],
            &[FACTURA, &["", "", "1", "Propia", "20/01/2025", "-100"]],
            "R",
        ),
        facturas(
            "el mismo número de dos series en un archivo",
            &[],
            &[
                FACTURA,
                &["", "", "1", "Propia", "10/01/2025", "100"],
                &["", "", "1", "Secreta", "20/01/2025", "200"],
            ],
            "NR",
        ),
        Archivo {
            que: "la misma referencia de dos proveedores",
            kind: Kind::Products,
            antes: &[&["R-1", "Tornillo", "1"]],
            filas: &[
                &["referencia", "nombre", "precio"],
                &["R-1", "Lámpara", "40"],
            ],
            espera: "R",
        },
    ];
    for a in &casos {
        let (_, filas) = a.caso().comprobar(&Principal::owner("ana"));
        let dudosa = filas.last().unwrap();
        assert!(!dudosa.can.contains(&Action::Create), "{}", a.que);
        let porque = |m: &&str| m.starts_with("No se puede crear aparte: ");
        assert!(
            avisos(dudosa).iter().any(porque),
            "{}: {:?}",
            a.que,
            avisos(dudosa)
        );
    }
    prueba(&casos);
}
/// Una fila que se elige como la buena no se omite: a ella apuntan las que la repiten.
#[test]
fn la_menos_completa_cede_ante_la_completa_y_esa_entra() {
    let de = |que, kind, filas| Archivo {
        que,
        kind,
        antes: &[],
        filas,
        espera: "DN",
    };
    let casos = [
        de(
            "la misma persona sin teléfono y con él",
            Kind::Clients,
            &[
                CORREO,
                &["", "Ana Gil", "ana@example.org", ""],
                &["", "Ana Gil", "ana@example.org", "600000001"],
            ],
        ),
        de(
            "el mismo producto sin descripción y con ella",
            Kind::Products,
            &[
                &["referencia", "nombre", "precio", "descripcion"],
                &["CAM", "Camiseta", "10", ""],
                &["CAM", "Camiseta", "10", "De algodón"],
            ],
        ),
        de(
            "la misma venta sin fecha y con ella",
            Kind::Deals,
            &[
                VENTA,
                &["P-1", "Web", "Propia", "1000", "", ""],
                &["P-1", "Web", "Propia", "1000", "01/05/2030", ""],
            ],
        ),
        de(
            "la misma factura sin código y con él",
            Kind::Invoices,
            &[
                FACTURA,
                &["", "A", "1", "Propia", "10/01/2025", "100"],
                &["7", "A", "1", "Propia", "10/01/2025", "100"],
            ],
        ),
    ];
    for a in &casos {
        let (_, filas) = a.caso().comprobar(&Principal::owner("ana"));
        assert_eq!(filas[0].dup.as_ref().unwrap().row, 3, "{}", a.que);
        assert!(filas[1].dup.is_none(), "{}", a.que);
    }
    prueba(&casos);
    prueba(&[
        Archivo {
            que: "tres, y las dos últimas con otro teléfono",
            kind: Kind::Clients,
            antes: &[],
            filas: &[
                CORREO,
                &["", "Ana Gil", "ana@example.org", ""],
                &["", "Ana Gil", "ana@example.org", "600000001"],
                &["", "Ana Gil", "ana@example.org", "600000002"],
            ],
            espera: "DND",
        },
        Archivo {
            que: "la que solo está en una que también se omite",
            kind: Kind::Clients,
            antes: &[],
            filas: &[
                CORREO,
                &["", "Ana Gil", "ana@example.org", "600000001"],
                &["", "Ana Gil", "", "600000002"],
                &["", "Ana Gil", "ana@example.org", "600000002"],
            ],
            espera: "NND",
        },
    ]);
    // Las filas de un proyecto lo forman entre todas: ninguna se omite.
    let proyecto = Archivo {
        que: "un proyecto sin fecha y con ella",
        kind: Kind::Projects,
        antes: &[],
        filas: &[
            PROYECTO,
            &["", "Web", "Propia", "", ""],
            &["", "Web", "Propia", "01/02/2025", ""],
        ],
        espera: "NN",
    };
    let caso = proyecto.caso();
    let salen = [letras(&importa(&caso)), letras(&importa(&caso))];
    assert_eq!((salen, cuantos(&caso)), (["NN", "DD"].map(String::from), 1));
}
/// Con un código que se reparte entre varias, la fila que dice menos tampoco le quita su registro a la que dice más.
#[test]
fn la_fila_que_dice_menos_no_le_quita_su_ficha_a_otra() {
    let a = Archivo {
        que: "dos sedes con el correo de otro y un código de zona",
        kind: Kind::Clients,
        antes: &[],
        filas: &[
            &["id_externo", "nombre", "empresa", "email", "telefono"],
            &["3", "Juan García", "", "info@example.org", ""],
            &["4", "Juan García", "", "b@example.org", ""],
            &["2", "Bar Paco", "", "", ""],
            &["4", "Bar Paco", "Ruiz SL", "info@example.org", "934000002"],
            &["2", "Bar Paco", "Ruiz SL", "b@example.org", "934000001"],
            &["2", "Comunidad de Propietarios", "", "", ""],
        ],
        espera: "NNDNNN",
    };
    prueba(&[a]);
}
/// Dentro de un archivo entran todos: la referencia se la queda el primero y se avisa.
#[test]
fn productos_distintos_con_la_misma_referencia_entran_todos() {
    const TALLAS: &[&str] = &["referencia", "nombre", "precio"];
    let de = |que, antes, filas, espera| Archivo {
        que,
        kind: Kind::Products,
        antes,
        filas,
        espera,
    };
    let (s, m, l) = (
        &["CAM", "Camiseta S", "10"][..],
        &["CAM", "Camiseta M", "10"][..],
        &["CAM", "Camiseta L", "12"][..],
    );
    let tallas = de(
        "tres tallas con la misma referencia",
        &[],
        Box::leak(Box::new([TALLAS, s, m, l])),
        "NNN",
    );
    let (_, filas) = tallas.caso().comprobar(&Principal::owner("ana"));
    for fila in &filas[1..] {
        let usada =
            "La referencia de esta fila ya la usa la fila 2 de este archivo y no se guardará.";
        assert_eq!(avisos(fila), [usada]);
    }
    prueba(&[
        tallas,
        de(
            "la misma referencia de dos proveedores en un archivo",
            &[],
            &[TALLAS, &["R-1", "Tornillo", "1"], &["R-1", "Lámpara", "40"]],
            "NN",
        ),
        de(
            "la misma talla con otro precio",
            &[],
            Box::leak(Box::new([TALLAS, s, &["CAM", "Camiseta S", "12"]])),
            "ND",
        ),
    ]);
    // Si una ya está en el CRM, las demás se pueden crear aparte, y otra vez no cambian nada.
    let crecen = [
        de(
            "un listado que crece",
            Box::leak(Box::new([s])),
            Box::leak(Box::new([TALLAS, s, m, l])),
            "DRR",
        ),
        de(
            "un listado en el que ya no está la primera",
            Box::leak(Box::new([s])),
            Box::leak(Box::new([TALLAS, m, l])),
            "RR",
        ),
    ];
    for a in &crecen {
        let mut caso = a.caso();
        caso.input.policy.weak = Action::Create;
        let salen = a.espera.replace('R', "N");
        assert_eq!(letras(&importa(&caso)), salen, "{}", a.que);
        assert_eq!(cuantos(&caso), 3, "{}", a.que);
        let hay = productos(&caso);
        assert_eq!(hay.iter().filter(|p| p.0 == "CAM").count(), 1, "{}", a.que);
        assert_eq!(
            letras(&importa(&caso)),
            "D".repeat(salen.len()),
            "{}",
            a.que
        );
        assert_eq!(productos(&caso), hay, "{}", a.que);
        // Con otro precio es la talla que se llama igual, no la que tiene la referencia.
        let otro = de(
            "",
            &[],
            Box::leak(Box::new([TALLAS, &["CAM", "Camiseta M", "15"]])),
            "",
        );
        std::fs::copy(&otro.caso().input.rows, &caso.input.rows).unwrap();
        caso.input.policy.weak = Action::Review;
        let (_, filas) = caso.comprobar(&Principal::owner("ana"));
        assert_eq!(letras(&filas), "R", "{}", a.que);
        assert_eq!(
            filas[0].dup.as_ref().unwrap().label,
            "Camiseta M",
            "{}",
            a.que
        );
    }
    prueba(&crecen);
}
/// El proyecto que nace de un presupuesto aceptado se exporta como los demás, y al volver es el mismo.
#[test]
fn el_proyecto_de_un_presupuesto_no_se_duplica() {
    let presupuesto = |estado: &str| {
        let q = serde_json::json!({
            "number": "P-0001-001", "date": "2025-01-10", "item": "Reforma", "qty": 1, "unit": 100_000,
            "rate": 21, "tax": 21_000, "total": 121_000, "status": estado,
        });
        let mut fichas = dos().map(sin_ventas);
        fichas[0].quotes = vec![serde_json::from_value(q).unwrap()];
        fichas
    };
    let ana = Principal::owner("ana");
    let filas = |estado: &str, filas: &[&[&'static str]], ajustes: serde_json::Value| {
        let caso = Caso::new(Kind::Projects, &presupuesto(estado), filas);
        caso.ajusta(|s| s["projects"] = ajustes);
        caso.comprobar(&ana).1
    };
    let sin = || serde_json::json!({});
    let igual: &[&[&'static str]] = &[PROYECTO, &["", "Reforma", "Propia", "", ""]];
    let salen = filas("Aceptado", igual, sin());
    assert_eq!(
        (letras(&salen), &*salen[0].can),
        ("D".into(), &[Action::Skip][..])
    );
    // Sin aceptar todavía no hay proyecto.
    assert_eq!(letras(&filas("Enviado", igual, sin())), "N");
    // Con el título, las fechas y el coste que le hayan puesto en el tablero.
    let suyo = || serde_json::json!({"P-0001-001": {"title": "Reforma del baño", "start": "2025-02-01", "budget": 90_000}});
    let tal_cual: &[&[&'static str]] = &[
        PROYECTO,
        &["", "Reforma del baño", "Propia", "01/02/2025", "900"],
    ];
    assert_eq!(letras(&filas("Aceptado", tal_cual, suyo())), "D");
    // Con otra fecha puede ser otro: se omite o se crea aparte, porque importar no cambia los proyectos.
    let otra: &[&[&'static str]] = &[
        PROYECTO,
        &["", "Reforma del baño", "Propia", "01/02/2026", "900"],
    ];
    let salen = filas("Aceptado", otra, suyo());
    assert_eq!(
        (letras(&salen), &*salen[0].can),
        ("R".into(), &[Action::Create, Action::Skip][..])
    );
    // De otro cliente es otro.
    let ajeno: &[&[&'static str]] = &[PROYECTO, &["", "Reforma", "Secreta", "", ""]];
    assert_eq!(letras(&filas("Aceptado", ajeno, sin())), "N");
}
#[test]
fn una_factura_con_otro_numero_no_cambia_la_que_lleva_su_codigo() {
    let caso = Archivo {
        que: "la 16, igual que la 15 en todo lo demás",
        kind: Kind::Invoices,
        antes: &[&["7", "A", "15", "Propia", "10/01/2025", "100"]],
        filas: &[FACTURA, &["7", "A", "16", "Propia", "10/01/2025", "100"]],
        espera: "R",
    };
    let (_, filas) = caso.caso().comprobar(&Principal::owner("ana"));
    let ofrece = [Action::Create, Action::Fill, Action::Update, Action::Skip];
    assert_eq!(filas[0].can, ofrece);
    let listado = Archivo {
        que: "el listado de otro mes con el número de línea",
        kind: Kind::Invoices,
        antes: &[
            &["1", "A", "1", "Propia", "10/01/2025", "100"],
            &["2", "A", "2", "Secreta", "20/01/2025", "200"],
        ],
        filas: &[
            FACTURA,
            &["1", "A", "3", "Propia", "10/02/2025", "100"],
            &["2", "A", "4", "Secreta", "20/02/2025", "250"],
        ],
        espera: "RR",
    };
    prueba(&[caso, listado]);
}
#[test]
fn corregir_una_columna_del_mismo_registro_no_pregunta() {
    let u = |que, kind, antes, filas| Archivo {
        que,
        kind,
        antes,
        filas,
        espera: "U",
    };
    prueba(&[
        u(
            "renombrar una oportunidad sin importe",
            Kind::Deals,
            &[&["P-1", "Web", "Propia", "", "", "Abierta"]],
            &[
                VENTA,
                &["P-1", "Web corporativa", "Propia", "", "", "Abierta"],
            ],
        ),
        u(
            "corregir el año de una factura",
            Kind::Invoices,
            &[&["7", "A", "15", "Propia", "10/01/2025", "100"]],
            &[FACTURA, &["7", "A", "15", "Propia", "10/01/2026", "100"]],
        ),
        u(
            "mudarse",
            Kind::Clients,
            &[&["101", "Bar Paco", "C/ Mayor 1", "Madrid"]],
            &[SITIO, &["101", "Bar Paco", "Av. del Mar 7", "Málaga"]],
        ),
        u(
            "subir un precio",
            Kind::Products,
            &[&["1", "Camiseta", "10", "Talla M"]],
            &[PRODUCTO, &["1", "Camiseta", "12", "Talla M"]],
        ),
        // Sin código, por la clave que es solo suya.
        u(
            "pasar de fase una ficha",
            Kind::Clients,
            &[&["Ana Gil", "ana@example.org", "Lead"]],
            &[
                &["nombre", "email", "estado"],
                &["Ana Gil", "ana@example.org", "Cliente"],
            ],
        ),
        u(
            "cambiar el precio y la descripción de una referencia",
            Kind::Products,
            &[&["CAM", "Camiseta", "10", "De algodón"]],
            &[
                &["referencia", "nombre", "precio", "descripcion"],
                &["CAM", "Camiseta", "12", "De lino"],
            ],
        ),
        u(
            "cobrar una factura",
            Kind::Invoices,
            &[&["A", "1", "Propia", "10/01/2025", "100", "Pendiente"]],
            &[
                &["serie", "numero", "cliente", "emision", "total", "estado"],
                &["A", "1", "Propia", "10/01/2025", "100", "Pagada"],
            ],
        ),
        u(
            "corregir el total de una factura",
            Kind::Invoices,
            &[&["", "A", "1", "Propia", "10/01/2025", "100"]],
            &[FACTURA, &["", "A", "1", "Propia", "10/01/2025", "121"]],
        ),
    ]);
    let r = |que, kind, antes, filas| Archivo {
        que,
        kind,
        antes,
        filas,
        espera: "R",
    };
    prueba(&[
        r(
            "cambiar el cliente de una oportunidad",
            Kind::Deals,
            &[&["P-1", "Web", "Propia", "1000", "", "Abierta"]],
            &[VENTA, &["P-1", "Web", "Secreta", "1000", "", "Abierta"]],
        ),
        r(
            "cambiar el nombre de un proyecto",
            Kind::Projects,
            &[&["O-1", "Reforma", "Propia", "", ""]],
            &[PROYECTO, &["O-1", "Reforma integral", "Propia", "", ""]],
        ),
    ]);
}
/// Lo que no se guarda se dice, y a quién se parece también.
#[test]
fn lo_que_una_fila_trae_distinto_de_otra_no_se_pierde_sin_aviso() {
    let dice = |a: Archivo, espera: &str, aviso: &str| {
        let (_, filas) = a.caso().comprobar(&Principal::owner("ana"));
        assert_eq!(letras(&filas), espera, "{}", a.que);
        let ultima = avisos(filas.last().unwrap());
        assert!(ultima.contains(&aviso), "{}: {ultima:?}", a.que);
    };
    let nuevo = |que, kind, filas| Archivo {
        que,
        kind,
        antes: &[],
        filas,
        espera: "",
    };
    dice(
        nuevo(
            "dos bares",
            Kind::Clients,
            &[
                SITIO,
                &["1", "Bar Paco", "Mayor 1", ""],
                &["2", "Bar Paco", "Sol 2", ""],
            ],
        ),
        "NN",
        "El nombre y la empresa coinciden con la fila 2 de este archivo. Comprueba que no sea la misma persona.",
    );
    dice(
        nuevo(
            "el mismo código",
            Kind::Clients,
            &[
                SITIO,
                &["1", "Bar Paco", "Mayor 1", ""],
                &["1", "Bar Paco", "Sol 2", ""],
            ],
        ),
        "ND",
        "Se importa la fila 2. De esta no se guarda lo que trae distinto: la dirección.",
    );
    dice(
        nuevo(
            "una fila más del proyecto con otras fechas",
            Kind::Projects,
            &[
                PROYECTO,
                &["O-1", "Web", "Propia", "01/01/2025", ""],
                &["O-1", "Web", "Propia", "01/02/2025", "900"],
            ],
        ),
        "NN",
        "De esta fila no se guarda lo que trae distinto de aquella: la fecha de inicio, el presupuesto.",
    );
}
#[test]
fn el_proyecto_interno_vuelve_a_su_sitio() {
    prueba(&[Archivo {
        que: "un proyecto sin cliente exportado",
        kind: Kind::Projects,
        antes: &[&["", "Inventario", "", "", ""]],
        filas: &[PROYECTO, &["", "Inventario", "Interno", "", ""]],
        espera: "D",
    }]);
}
#[test]
fn un_dato_escrito_de_otra_forma_no_contradice() {
    let a = Archivo {
        que: "la misma ficha escrita de otra forma",
        kind: Kind::Clients,
        antes: &[&[
            "",
            "Bar Paco",
            "Calle Mayor, nº 1",
            "Málaga",
            "+34 934 000 001",
            "08001",
        ]],
        filas: &[
            &[
                "id_externo",
                "nombre",
                "direccion",
                "ciudad",
                "telefono",
                "cp",
            ],
            &["", "BAR PACO", "C/ Mayor 1", "MALAGA", "934000001", "8001"],
        ],
        espera: "U",
    };
    let (_, filas) = a.caso().comprobar(&Principal::owner("ana"));
    assert!(
        filas[0].dup.as_ref().is_some_and(|d| !d.weak),
        "{:?}",
        filas[0].s
    );
}
