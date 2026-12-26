//! Lo que se cumple siempre al importar, con archivos al azar de los cinco tipos y todas las opciones. La semilla es
//! fija: si algo falla, falla siempre igual. Los datos salen de listas cortas, para que se repitan mucho.
use super::*;

/// Números al azar (xorshift).
struct Azar(u64);
impl Azar {
    fn hasta(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn uno<'a>(&mut self, de: &[&'a str]) -> &'a str {
        de[self.hasta(de.len())]
    }
    fn baraja<T>(&mut self, lista: &mut [T]) {
        for i in (1..lista.len()).rev() {
            lista.swap(i, self.hasta(i + 1))
        }
    }
}
/// Una columna del archivo, el campo del registro en que queda y lo que puede traer.
type Columna = (&'static str, &'static str, &'static [&'static str]);
struct Tipo {
    kind: Kind,
    /// La primera es el identificador externo.
    columnas: &'static [Columna],
    /// Las que forman su clave única y su clave blanda, por su posición.
    unica: &'static [usize],
    clave: &'static [usize],
    /// Hasta dónde son datos propios, sin contar el nombre.
    propios: &'static [usize],
}
const CODIGOS: &[&str] = &["", "", "1", "2", "3", "4", "5", "MAD"];
const TIPOS: [Tipo; 5] = [
    Tipo {
        kind: Kind::Clients,
        columnas: &[
            ("id_externo", "ext", CODIGOS),
            (
                "nombre",
                "name",
                &[
                    "Juan García",
                    "Ana López",
                    "Bar Paco",
                    "Comunidad de Propietarios",
                ],
            ),
            ("empresa", "company", &["", "", "", "Seat", "Ruiz SL"]),
            (
                "email",
                "email",
                &[
                    "",
                    "",
                    "",
                    "a@example.org",
                    "b@example.org",
                    "info@example.org",
                ],
            ),
            ("telefono", "phone", &["", "", "934000001", "934000002"]),
            ("nif", "tax", &["", "", "", "", "10000001S", "10000002Q"]),
            ("direccion", "address", &["", "", "Mayor 1", "Sol 7"]),
            ("ciudad", "city", &["", "", "Madrid", "Toledo"]),
        ],
        unica: &[3],
        clave: &[1],
        propios: &[0, 2, 3, 4, 5, 6, 7],
    },
    Tipo {
        kind: Kind::Products,
        columnas: &[
            ("id_externo", "ext", CODIGOS),
            ("nombre", "name", &["Camiseta", "Pantalón", "Gorra"]),
            (
                "referencia",
                "reference",
                &["", "", "", "R-1", "R-2", "R-3"],
            ),
            ("precio", "unit", &["10", "12", "20"]),
            ("descripcion", "detail", &["", "", "Talla M", "Talla L"]),
        ],
        unica: &[2],
        clave: &[1],
        propios: &[0, 2, 3, 4],
    },
    Tipo {
        kind: Kind::Deals,
        columnas: &[
            ("id_externo", "ext", CODIGOS),
            ("nombre", "name", &["Web", "Mantenimiento"]),
            ("cliente", "", &["Propia", "Secreta"]),
            ("importe", "amount", &["", "1000", "1500"]),
            ("cierre", "close", &["", "", "01/05/2030", "01/05/2031"]),
        ],
        unica: &[],
        clave: &[1, 2],
        propios: &[0, 3, 4],
    },
    Tipo {
        kind: Kind::Invoices,
        columnas: &[
            ("id_externo", "ext", CODIGOS),
            ("numero", "number", &["1", "2", "3", "4", "5", "6"]),
            ("cliente", "name", &["Propia", "Secreta"]),
            (
                "emision",
                "date",
                &["10/01/2025", "20/01/2025", "10/01/2026"],
            ),
            ("total", "total", &["100", "121", "200"]),
        ],
        unica: &[1, 3],
        clave: &[1, 3],
        propios: &[0, 2, 3, 4],
    },
    Tipo {
        kind: Kind::Projects,
        columnas: &[
            ("id_externo", "ext", CODIGOS),
            ("proyecto", "title", &["Web", "Mantenimiento", "Obra"]),
            ("cliente", "client", &["", "Propia", "Secreta"]),
            ("inicio", "start", &["", "", "01/02/2025", "01/02/2026"]),
            ("presupuesto", "budget", &["", "", "1000", "1500"]),
        ],
        unica: &[],
        clave: &[1, 2],
        propios: &[0, 3, 4],
    },
];
type Hoja = Vec<Vec<String>>;
#[derive(Clone, Copy, Debug)]
struct Opciones {
    dup: Action,
    weak: Action,
    casilla: bool,
}
impl Opciones {
    fn todas() -> Vec<Opciones> {
        let mut todas = vec![];
        for dup in [Action::Skip, Action::Fill, Action::Update] {
            for weak in [
                Action::Review,
                Action::Create,
                Action::Fill,
                Action::Update,
                Action::Skip,
            ] {
                todas.extend([false, true].map(|casilla| Opciones { dup, weak, casilla }))
            }
        }
        todas
    }
}
impl Tipo {
    fn hoja(&self, azar: &mut Azar) -> Hoja {
        let filas = 2 + azar.hasta(9);
        let fila = |azar: &mut Azar| {
            self.columnas
                .iter()
                .map(|c| azar.uno(c.2).to_owned())
                .collect()
        };
        let mut hoja: Hoja = (0..filas).map(|_| fila(azar)).collect();
        // Copias a medias, delante de la fila completa.
        for _ in 0..azar.hasta(4) {
            let completa = azar.hasta(hoja.len());
            let mut copia = hoja[completa].clone();
            for (dato, columna) in copia.iter_mut().zip(self.columnas) {
                if columna.2.contains(&"") && azar.hasta(2) == 0 {
                    dato.clear()
                }
            }
            hoja.insert(azar.hasta(completa + 1), copia)
        }
        hoja
    }
    fn vacio(&self) -> Caso {
        let columnas: Vec<&'static str> = self.columnas.iter().map(|c| c.0).collect();
        let fichas = match self.kind {
            Kind::Clients | Kind::Products => vec![],
            _ => dos().map(sin_ventas).to_vec(),
        };
        Caso::new(self.kind, &fichas, &[&columnas])
    }
    /// Cambia el archivo por este y las opciones por estas.
    fn trae(&self, caso: &mut Caso, hoja: &Hoja, op: Opciones) {
        let columnas = vec![self.columnas.iter().map(|c| c.0.to_owned()).collect()];
        escribe(caso, [&columnas, hoja]);
        let campos = self.columnas.iter().map(|c| c.1.to_owned());
        caso.input.policy = Policy {
            dup: op.dup,
            weak: op.weak,
            own_ids: op.casilla,
            update: campos.collect(),
            ..Policy::default()
        }
    }
    /// Los registros, con las mismas columnas que el archivo y el identificador de PulsePyme delante.
    fn registros(&self, caso: &Caso) -> Hoja {
        let quien = |id: u64| ["", "Propia", "Secreta"][id as usize].to_owned();
        let con = |id: String, get: &dyn Fn(&str) -> String| {
            let datos = self.columnas.iter().map(|c| match c.1 {
                "client" | "" => get("client"),
                clave => match (
                    get(clave),
                    records::is_money(clave) || ["unit", "budget"].contains(&clave),
                ) {
                    (v, true) => euros(&v),
                    (v, false) => v,
                },
            });
            [id].into_iter().chain(datos).collect::<Vec<String>>()
        };
        match self.kind {
            Kind::Clients => {
                let fichas = caso.fichas().into_iter();
                fichas
                    .map(|c| con(c.id.to_string(), &|k| records::contact_get(&c, k)))
                    .collect()
            }
            Kind::Products => {
                let lista: Vec<sales::Product> = records::list(&caso.db, sales::PRODUCTS).unwrap();
                let lista = lista.into_iter();
                lista
                    .map(|p| con(p.id.to_string(), &|k| records::product_get(&p, k)))
                    .collect()
            }
            Kind::Deals => {
                let mut todas = vec![];
                for c in caso.fichas() {
                    for d in &c.deals {
                        todas.push(con(format!("{}-{}", c.id, d.id), &|k| match k {
                            "client" => quien(c.id),
                            _ => records::deal_get(d, k),
                        }))
                    }
                }
                todas
            }
            Kind::Invoices => {
                let lista: Vec<Past> = records::list(&caso.db, records::PAST).unwrap_or_default();
                let lista = lista.into_iter();
                lista
                    .map(|p| con(p.id.to_string(), &|k| records::past_get(&p, k)))
                    .collect()
            }
            Kind::Projects => {
                let s = caso.ajustes();
                let hojas = s.projects().iter().map(|(k, p)| p.sheet(k));
                hojas
                    .map(|h| {
                        con(String::new(), &|k| match k {
                            "ext" => h.ext.clone(),
                            "title" => h.title.clone(),
                            "client" => quien(h.client),
                            "start" => h.start.clone(),
                            _ => h.budget.to_string(),
                        })
                    })
                    .collect()
            }
        }
    }
    fn clave(&self, fila: &[String]) -> Vec<String> {
        self.clave
            .iter()
            .map(|c| anual(self, *c, &fila[*c]))
            .collect()
    }
    /// Su clave única, si la tiene entera.
    fn unica(&self, fila: &[String]) -> Option<Vec<String>> {
        let datos: Vec<String> = self
            .unica
            .iter()
            .map(|c| anual(self, *c, &fila[*c]))
            .collect();
        (!datos.is_empty() && datos.iter().all(|d| !d.is_empty())).then_some(datos)
    }
}
/// De una factura, solo cuenta el año.
fn anual(tipo: &Tipo, columna: usize, v: &str) -> String {
    let fecha = tipo.columnas[columna].1 == "date";
    if fecha {
        limpio(v).chars().take(4).collect()
    } else {
        limpio(v)
    }
}
/// Escribe el archivo con estas filas, la de los encabezados incluida.
fn escribe(caso: &Caso, partes: [&Hoja; 2]) {
    let filas = partes.into_iter().flatten().map(|f| {
        let celdas: Vec<String> = f.iter().map(|v| CellKind::Text.cell(v)).collect();
        records::json(&celdas).unwrap() + "\n"
    });
    std::fs::write(&caso.input.rows, filas.collect::<String>()).unwrap()
}
fn euros(cents: &str) -> String {
    match cents.parse::<i64>() {
        Ok(0) | Err(_) => String::new(),
        Ok(v) => (v / 100).to_string(),
    }
}
/// Un dato, igual en el archivo y en el CRM.
fn limpio(v: &str) -> String {
    let dia = |v: &str| {
        let partes: Vec<&str> = v.split('/').collect();
        matches!(partes[..], [_, _, a] if a.len() == 4)
            .then(|| format!("{}-{}-{}", partes[2], partes[1], partes[0]))
    };
    let tel = values::phone_key(v);
    match dia(v) {
        Some(fecha) => fecha,
        None if tel.len() == 9 && tel.starts_with("934") => tel,
        None => v.trim().to_lowercase(),
    }
}
/// Comprueba el archivo y lo guarda.
fn importa(caso: &Caso) -> Vec<Review> {
    let ana = Principal::owner("ana");
    let (a, filas) = caso.comprobar(&ana);
    if a.counts.importable() {
        caso.guardar(&ana, &a).unwrap();
    }
    repetidas(&filas);
    filas
}
/// I6. La que repite otra fila del archivo lo hace de una que entra, actualiza, está por decidir o es de un registro del
/// CRM: nunca de una que también se queda fuera, ni de sí misma.
fn repetidas(filas: &[Review]) {
    let de = |r: &Review| r.dup.as_ref().map_or(0, |d| d.row);
    for r in filas.iter().filter(|r| de(r) != 0) {
        let otra = filas.iter().find(|otra| otra.n == de(r));
        let otra = otra.filter(|otra| otra.n != r.n && de(otra) == 0);
        let sale = |s| matches!(s, Outcome::New | Outcome::Updated | Outcome::Undecided);
        let vale =
            |otra: &Review| sale(otra.s) || otra.s == Outcome::Duplicate && otra.dup.is_some();
        assert!(
            otra.is_some_and(vale),
            "la fila {} repite la {}: {}",
            r.n,
            de(r),
            filas
                .iter()
                .map(|r| format!(
                    "\n  {} {} {:?} {:?}",
                    r.n,
                    r.s,
                    r.dup.as_ref().map(Dup::reason),
                    avisos(r)
                ))
                .collect::<String>()
        );
    }
}
fn letras(filas: &[Review]) -> String {
    filas.iter().map(|r| r.s.to_string()).collect()
}
/// Lo que se dice de las filas que no son «D», para entender un fallo.
fn cuentan(filas: &[Review]) -> String {
    let otras = filas.iter().filter(|r| r.s != Outcome::Duplicate);
    let una = |r: &Review| {
        format!(
            "\n  fila {} {}: {} {:?}",
            r.n,
            r.s,
            r.dup
                .as_ref()
                .map_or(String::new(), |d| format!("{} · {}", d.label, d.reason())),
            avisos(r)
        )
    };
    otras.map(una).collect()
}
/// Cuántos archivos de cada tipo. En la batería normal, pocos; `PULSEPYME_AZAR=20` prueba veinte veces más.
fn veces(pocos: usize) -> usize {
    let mas = std::env::var("PULSEPYME_AZAR").ok();
    pocos * mas.and_then(|v| v.parse().ok()).unwrap_or(1)
}
/// Recorre archivos al azar de cada tipo: `f` recibe el tipo, el archivo, los datos con los que decidir y dónde está.
fn recorre(semilla: u64, veces: usize, mut f: impl FnMut(&Tipo, &Hoja, &mut Azar, &str)) {
    for tipo in &TIPOS {
        let mut azar = Azar(semilla);
        for vez in 0..veces {
            let hoja = tipo.hoja(&mut azar);
            let donde = format!("{:?} {vez}: {hoja:?}", tipo.kind);
            f(tipo, &hoja, &mut azar, &donde)
        }
    }
}

/// I1. Importar otra vez el mismo archivo no crea ni cambia nada, ni la segunda vez ni la tercera.
#[test]
fn repetir_un_archivo_no_cambia_nada() {
    recorre(0x51ed, veces(2), |tipo, hoja, _, donde| {
        for op in Opciones::todas() {
            let mut caso = tipo.vacio();
            tipo.trae(&mut caso, hoja, op);
            importa(&caso);
            let hay = tipo.registros(&caso);
            for vez in 2..4 {
                let filas = importa(&caso);
                let salen = letras(&filas);
                assert!(
                    !salen.contains(['N', 'U']),
                    "{donde} {op:?} vez {vez}: {salen}{}",
                    cuentan(&filas)
                );
                assert_eq!(tipo.registros(&caso), hay, "{donde} {op:?} vez {vez}");
            }
        }
    });
}
/// I2. Ninguna fila se omite ni cambia un registro sin preguntar si algún dato propio la contradice, salvo que lleve
/// su clave única o su código. I3. Dentro del archivo solo se omite la que otra ya dice entera, o la que es la misma
/// por eso mismo.
#[test]
fn nada_se_funde_con_lo_que_lo_contradice() {
    recorre(0xbeef, veces(15), |tipo, hoja, azar, donde| {
        for casilla in [false, true] {
            let op = Opciones {
                dup: Action::Update,
                weak: Action::Review,
                casilla,
            };
            let crea = Opciones {
                weak: Action::Create,
                ..op
            };
            let mut caso = tipo.vacio();
            let corte = azar.hasta(hoja.len());
            tipo.trae(&mut caso, &hoja[..corte].to_vec(), crea);
            importa(&caso);
            let antes = tipo.registros(&caso);
            let trae = hoja[corte..].to_vec();
            tipo.trae(&mut caso, &trae, op);
            for (r, fila) in importa(&caso).iter().zip(&trae) {
                let segura = matches!(r.s, Outcome::Duplicate | Outcome::Updated);
                let Some(dup) = r.dup.as_ref().filter(|d| segura && !d.weak) else {
                    continue;
                };
                let dentro = dup.row > 0;
                let otra = match dentro {
                    true => trae.get(dup.row as usize - 2).cloned(),
                    false => {
                        let id = dup.id.replace('/', "-");
                        let suyo = antes.iter().find(|a| a[0] == id && !id.is_empty());
                        suyo.map(|a| a[1..].to_vec())
                    }
                };
                let Some(otra) = otra else { continue };
                let codigo = !fila[0].is_empty() && fila[0] == otra[0];
                let unica = tipo.unica(fila).is_some() && tipo.unica(fila) == tipo.unica(&otra);
                if codigo || unica {
                    continue;
                }
                // Un código que se reparte entre varias o que ha cambiado de dueño no contradice.
                let veces = |c: &str| {
                    let suyos = antes
                        .iter()
                        .map(|a| &a[1])
                        .chain(trae.iter().map(|f| &f[0]));
                    suyos.filter(|x| *x == c).count()
                };
                let vago = !dentro && (veces(&fila[0]) > 1 || veces(&otra[0]) > 1);
                let choca = |c: &&usize| {
                    let (a, b) = (limpio(&fila[**c]), limpio(&otra[**c]));
                    !(**c == 0 && vago) && !a.is_empty() && !b.is_empty() && a != b
                };
                let malos: Vec<_> = tipo.propios.iter().filter(choca).collect();
                assert!(
                    malos.is_empty(),
                    "{donde} corte {corte} casilla {casilla}: {fila:?} no es {otra:?}"
                );
                let falta = |(a, b): (&String, &String)| !a.is_empty() && limpio(a) != limpio(b);
                let entera = !fila.iter().zip(&otra).any(falta);
                assert!(
                    !dentro || entera,
                    "{donde} corte {corte}: {fila:?} no está en {otra:?}"
                );
            }
        }
    });
}
/// I4. Lo que sale del CRM vuelve a su sitio: tal cual, no cambia nada, y con una columna corregida se cambia esa.
/// Importar no cambia los proyectos, y no llevan identificador de PulsePyme: solo se comprueba lo primero.
#[test]
fn lo_que_sale_del_crm_vuelve_a_su_sitio() {
    recorre(0xcafe, veces(10), |tipo, hoja, azar, donde| {
        let op = Opciones {
            dup: Action::Update,
            weak: Action::Create,
            casilla: false,
        };
        let mut caso = tipo.vacio();
        tipo.trae(&mut caso, hoja, op);
        importa(&caso);
        let hay = tipo.registros(&caso);
        let proyectos = tipo.kind == Kind::Projects;
        let columnas: Vec<String> = ["id_crm"]
            .into_iter()
            .chain(tipo.columnas.iter().map(|c| c.0))
            .map(str::to_owned)
            .collect();
        let desde = usize::from(proyectos);
        let corta = |filas: &Hoja| filas.iter().map(|f| f[desde..].to_vec()).collect::<Hoja>();
        caso.input.mapping = campos(&columnas[desde..]);
        caso.input.policy.weak = Action::Review;
        escribe(&caso, [&corta(&vec![columnas]), &corta(&hay)]);
        let filas = importa(&caso);
        assert_eq!(
            letras(&filas),
            "D".repeat(hay.len()),
            "{donde}{}",
            cuentan(&filas)
        );
        if proyectos || hay.is_empty() {
            return;
        }
        // Una columna cualquiera de una fila cualquiera, con algo que no tenga nadie.
        let (fila, columna) = (azar.hasta(hay.len()), 1 + azar.hasta(tipo.columnas.len()));
        let nuevo = match tipo.columnas[columna - 1].0 {
            "email" => "nuevo@example.org",
            "telefono" => "934000099",
            "nif" => "10000009T",
            "precio" | "importe" | "total" => "77",
            "cierre" => "02/06/2032",
            "emision" => "03/01/2027",
            "cliente" => return,
            _ => "Cambiado 77",
        };
        let mut corregido = hay.clone();
        corregido[fila][columna] = nuevo.into();
        escribe(
            &caso,
            [
                &vec![
                    caso.input
                        .mapping
                        .iter()
                        .map(|c| c.unwrap().to_owned())
                        .collect(),
                ],
                &corregido,
            ],
        );
        let filas = importa(&caso);
        let mut espera = vec!['D'; hay.len()];
        espera[fila] = 'U';
        let espera: String = espera.into_iter().collect();
        assert_eq!(
            letras(&filas),
            espera,
            "{donde}, fila {fila}, columna {columna}{}",
            cuentan(&filas)
        );
        let queda = &tipo.registros(&caso)[fila][columna];
        assert_eq!(limpio(queda), limpio(nuevo), "{donde}, columna {columna}");
    });
}
/// Los campos de estas columnas.
fn campos(columnas: &[String]) -> Vec<Option<&'static str>> {
    let claves = TIPOS
        .iter()
        .flat_map(|t| t.columnas.iter().map(|c| c.0))
        .chain(["id_crm"]);
    let claves: Vec<&'static str> = claves.collect();
    columnas
        .iter()
        .map(|c| claves.iter().copied().find(|k| k == c))
        .collect()
}
/// I5. El orden de las filas no cambia qué registros quedan. Con la clave única o el código en dos filas distintas
/// vale la primera, y a un proyecto de varias filas lo describe la primera: esos archivos no cuentan. Qué registro se
/// queda el código o el correo que se repite, tampoco.
#[test]
fn el_orden_de_las_filas_no_cambia_lo_que_queda() {
    recorre(0xf00d, veces(15), |tipo, hoja, azar, donde| {
        let misma = |a: &Vec<String>, b: &Vec<String>| {
            let unica = tipo.unica(a).is_some() && tipo.unica(a) == tipo.unica(b);
            let juntas = tipo.kind == Kind::Projects && tipo.clave(a) == tipo.clave(b);
            unica
                || juntas && (a[0].is_empty() || b[0].is_empty())
                || !a[0].is_empty()
                    && a[0] == b[0]
                    && (tipo.clave(a) == tipo.clave(b) || tipo.kind == Kind::Clients)
        };
        let repite = |i: usize| hoja[..i].iter().any(|otra| misma(&hoja[i], otra));
        if (0..hoja.len()).any(repite) {
            return;
        }
        let quedan = |hoja: &Hoja| {
            let op = Opciones {
                dup: Action::Update,
                weak: Action::Create,
                casilla: false,
            };
            let mut caso = tipo.vacio();
            tipo.trae(&mut caso, hoja, op);
            importa(&caso);
            let mut todos = tipo.registros(&caso);
            for r in &mut todos {
                r.drain(..2);
            }
            todos.sort();
            todos
        };
        let antes = quedan(hoja);
        let mut otra = hoja.clone();
        azar.baraja(&mut otra);
        assert_eq!(quedan(&otra), antes, "{donde} frente a {otra:?}");
    });
}
