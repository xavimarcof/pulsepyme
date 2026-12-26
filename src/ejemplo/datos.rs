//! La empresa inventada: sus servicios, sus clientes y en qué anda cada uno. Las fechas salen de hoy.
use super::*;
use chrono::Days;
use sales::{Line, Product};

pub(super) struct Set {
    pub products: Vec<Product>,
    pub cards: Vec<Contact>,
    pub projects: Vec<(String, kanban::Project)>,
    pub bills: Vec<dashboard::Bill>,
}
/// Servicios del catálogo: nombre, precio en céntimos, categoría y explicación.
const SERVICES: [(&str, i64, &str, &str); 6] = [
    (
        "Visita y medición",
        6_000,
        "Visitas",
        "Se descuenta del presupuesto si se hace la obra.",
    ),
    (
        "Reforma de baño completa",
        480_000,
        "Reformas",
        "Hasta 6 m². Incluye fontanería, alicatado y sanitarios.",
    ),
    (
        "Cocina a medida",
        790_000,
        "Reformas",
        "Muebles, encimera y montaje. Electrodomésticos aparte.",
    ),
    (
        "Pintura de local o vivienda",
        165_000,
        "Pintura",
        "Hasta 90 m², dos manos.",
    ),
    (
        "Suelo laminado, por metro",
        3_200,
        "Suelos",
        "Material y colocación.",
    ),
    (
        "Mantenimiento anual",
        48_000,
        "Mantenimiento",
        "Dos revisiones al año y avisos urgentes.",
    ),
];
/// Una persona de contacto: nombre, empresa, dirección de correo, teléfono, ciudad y cómo llegó.
type Person = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);
const PEOPLE: [Person; 12] = [
    (
        "Marta Vidal",
        "Cafetería La Plaza",
        "marta@cafeterialaplaza.example",
        "600 000 001",
        "Valencia",
        "Web",
    ),
    (
        "Jorge Peña",
        "",
        "jorge.pena@correo.example",
        "600 000 002",
        "Valencia",
        "Recomendación",
    ),
    (
        "Nuria Costa",
        "Clínica Dental Costa",
        "nuria@clinicacosta.example",
        "600 000 003",
        "Castellón",
        "Web",
    ),
    (
        "Andrés Molina",
        "Molina Gestión",
        "andres@molinagestion.example",
        "600 000 004",
        "Sagunto",
        "Feria",
    ),
    (
        "Laura Ibáñez",
        "Hotel Miramar",
        "laura@hotelmiramar.example",
        "600 000 005",
        "Gandía",
        "Recomendación",
    ),
    (
        "Samuel Ortega",
        "Ortega Asesores",
        "samuel@ortegaasesores.example",
        "600 000 006",
        "Valencia",
        "Web",
    ),
    (
        "Elena Ruiz",
        "",
        "elena.ruiz@correo.example",
        "600 000 007",
        "Torrent",
        "Teléfono",
    ),
    (
        "Óscar Navarro",
        "Gimnasio Norte",
        "oscar@gimnasionorte.example",
        "600 000 008",
        "Paterna",
        "Feria",
    ),
    (
        "Carmen Soler",
        "Panadería Soler",
        "carmen@panaderiasoler.example",
        "600 000 009",
        "Valencia",
        "Recomendación",
    ),
    (
        "Diego Fuentes",
        "Librería Fuentes",
        "diego@libreriafuentes.example",
        "600 000 010",
        "Alzira",
        "Web",
    ),
    (
        "Isabel Romero",
        "",
        "isabel.romero@correo.example",
        "600 000 011",
        "Valencia",
        "Teléfono",
    ),
    (
        "Tomás Gil",
        "Talleres Gil",
        "tomas@talleresgil.example",
        "600 000 012",
        "Manises",
        "Web",
    ),
];
/// Quien prepara los datos: sabe qué día es y qué números tocan.
struct Maker {
    today: NaiveDate,
    first: u64,
    products: Vec<Product>,
}
impl Maker {
    /// El día que cae a `n` de hoy, hacia delante o hacia atrás.
    fn day(&self, n: i64) -> String {
        let days = Days::new(n.unsigned_abs());
        let day = if n < 0 {
            self.today - days
        } else {
            self.today + days
        };
        day.to_string()
    }
    /// Una línea del historial de hace `ago` días.
    fn past(&self, ago: u64, what: &str) -> String {
        let day = (self.today - Days::new(ago)).format("%d/%m/%Y");
        format!("{day} 10:15 UTC · {} · {what}", team::actor())
    }
    fn person(&self, n: usize, stage: Stage, ago: u64) -> Contact {
        let (name, company, email, phone, city, source) = PEOPLE[n];
        Contact {
            id: self.first + n as u64,
            name: name.into(),
            company: company.into(),
            email: email.into(),
            phone: phone.into(),
            stage,
            profile: Profile {
                city: city.into(),
                source: source.into(),
                ..Default::default()
            },
            history: vec![self.past(ago, "Alta")],
            ..Default::default()
        }
    }
    fn line(&self, service: usize, qty: i64) -> Line {
        let p = &self.products[service];
        Line {
            item: p.name.clone(),
            unit: p.unit,
            rate: p.rate,
            qty,
        }
    }
    /// Añade un presupuesto a una ficha: de hace cuántos días y con qué servicios.
    fn quote(&self, c: &mut Contact, status: QuoteStatus, ago: i64, lines: &[(usize, i64)]) {
        let mut lines: Vec<Line> = lines.iter().map(|(s, n)| self.line(*s, *n)).collect();
        let (tax, total) = (
            lines.iter().map(Line::tax).sum(),
            lines.iter().map(Line::total).sum(),
        );
        let first = lines.remove(0);
        c.quotes.push(Quote {
            number: format!("P-{:04}-{:03}", c.id, c.quotes.len() + 1),
            date: self.day(-ago),
            expires: self.day(30 - ago),
            review_days: sales::default_review(),
            contract: None,
            item: first.item,
            qty: first.qty,
            unit: first.unit,
            rate: first.rate,
            tax,
            total,
            status,
            extra: lines,
            client: Some((c.name.clone(), c.email.clone())),
            terms: "Mitad al empezar y el resto al terminar.".into(),
        });
    }
    /// Añade un seguimiento: dentro de cuántos días, de qué tipo, a qué hora y qué hay que hacer.
    fn task(&self, c: &mut Contact, when: i64, kind: &str, hour: &str, text: &str) -> Res<()> {
        let date = self.day(when);
        let plan = Action {
            tipo: kind.into(),
            hora: hour.into(),
            ..Default::default()
        };
        let day = date.parse().map_err(err)?;
        c.tasks.push(Task {
            revision: 0,
            schedule: activities::Schedule::parse(&plan, day)?,
            cancelled: false,
            uid: Task::new_uid()?,
            date,
            text: text.into(),
            done: false,
            quote: None,
        });
        Ok(())
    }
    /// Los cuatro que acaban de preguntar.
    fn leads(&self) -> Res<Vec<Contact>> {
        let mut marta = self.person(0, Stage::Lead, 1);
        marta.history.push(self.past(
            1,
            "Nota · Quiere cambiar el suelo y pintar antes del verano. Prefiere que la llamen por la mañana",
        ));
        self.task(
            &mut marta,
            1,
            "Llamada",
            "10:00",
            "Llamar para concretar la visita",
        )?;
        let mut jorge = self.person(1, Stage::Lead, 2);
        jorge.history.push(self.past(
            2,
            "Nota · Pregunta por una cocina. Viene de parte de Carmen",
        ));
        let mut nuria = self.person(2, Stage::Lead, 4);
        self.task(
            &mut nuria,
            0,
            "Seguimiento",
            "",
            "Mandarle fotos de trabajos parecidos",
        )?;
        let andres = self.person(3, Stage::Lead, 9);
        Ok(vec![marta, jorge, nuria, andres])
    }
    /// Los cuatro con un presupuesto en marcha o perdido.
    fn deals(&self) -> Res<Vec<Contact>> {
        let mut laura = self.person(4, Stage::Deal, 21);
        self.quote(&mut laura, QuoteStatus::Sent, 5, &[(1, 3), (0, 1)]);
        self.task(
            &mut laura,
            2,
            "Seguimiento",
            "",
            "Preguntar si ha visto el presupuesto",
        )?;
        let mut samuel = self.person(5, Stage::Deal, 12);
        self.quote(&mut samuel, QuoteStatus::Draft, 1, &[(3, 1), (4, 45)]);
        self.task(
            &mut samuel,
            3,
            "Reunión",
            "12:00",
            "Enseñarle muestras de suelo",
        )?;
        let mut elena = self.person(6, Stage::Deal, 30);
        self.quote(&mut elena, QuoteStatus::Sent, 12, &[(2, 1)]);
        self.task(
            &mut elena,
            -1,
            "Seguimiento",
            "",
            "Volver a llamar: dudaba con el color de la encimera",
        )?;
        let mut oscar = self.person(7, Stage::Deal, 45);
        self.quote(&mut oscar, QuoteStatus::Rejected, 38, &[(1, 2)]);
        oscar.history.push(self.past(
            30,
            "Nota · Lo deja para el año que viene. Volver a preguntar en enero",
        ));
        Ok(vec![laura, samuel, elena, oscar])
    }
    /// Tres clientes con trabajo aceptado y uno antiguo.
    fn clients(&self) -> Res<Vec<Contact>> {
        let mut carmen = self.person(8, Stage::Client, 80);
        self.quote(&mut carmen, QuoteStatus::Accepted, 60, &[(3, 1), (0, 1)]);
        let mut diego = self.person(9, Stage::Client, 55);
        self.quote(&mut diego, QuoteStatus::Accepted, 34, &[(4, 80), (3, 1)]);
        self.task(
            &mut diego,
            4,
            "Llamada",
            "09:30",
            "Avisarle de cuándo termina la obra",
        )?;
        let mut isabel = self.person(10, Stage::Client, 26);
        self.quote(&mut isabel, QuoteStatus::Accepted, 8, &[(1, 1)]);
        let tomas = self.person(11, Stage::Archived, 200);
        Ok(vec![carmen, diego, isabel, tomas])
    }
    fn project(&self, c: &Contact, title: &str, phase: usize, due: i64, tasks: Tasks) -> Named {
        let sheet = kanban::Sheet {
            title: title.into(),
            client: c.id,
            phase,
            start: self.day(due - 21),
            due: self.day(due),
            tasks: tasks.iter().map(|(t, done)| ((*t).into(), *done)).collect(),
            ..Default::default()
        };
        let line = format!(
            "{} · {} · Proyecto de ejemplo",
            self.today.format("%d/%m/%Y"),
            team::actor()
        );
        let key = c.quotes[0].number.clone();
        (key, kanban::Project::imported(sheet, line))
    }
    /// La factura del primer presupuesto de esa ficha: cuándo se hizo, cuándo vence y qué parte se ha cobrado.
    fn bill(&self, c: &Contact, n: usize, ago: i64, due: i64, paid: Paid) -> dashboard::Bill {
        let q = &c.quotes[0];
        let share = |(percent, when, note): &(i64, i64, &'static str)| {
            let at = format!("{}T11:00:00+01:00", self.day(-when));
            (q.total * percent / 100, at, *note)
        };
        dashboard::Bill {
            quote: q.number.clone(),
            reference: format!("EJEMPLO-{}-{n}", c.id),
            date: self.day(-ago),
            due: self.day(due),
            total: q.total,
            paid: paid.iter().map(share).collect(),
        }
    }
}
type Named = (String, kanban::Project);
/// Tareas de un proyecto y si están hechas.
type Tasks<'a> = &'a [(&'a str, bool)];
/// Cobros de una factura: qué parte, hace cuántos días y con qué nota.
type Paid<'a> = &'a [(i64, i64, &'static str)];

/// Todo lo del ejemplo, con las fichas numeradas desde `card` y los servicios desde `product`.
pub(super) fn company(today: NaiveDate, card: u64, product: u64) -> Res<Set> {
    let services = SERVICES.iter().zip(product..);
    let maker = Maker {
        today,
        first: card,
        products: services
            .map(|((name, unit, category, detail), id)| Product {
                id,
                name: (*name).into(),
                unit: *unit,
                rate: 21,
                active: true,
                reference: String::new(),
                detail: (*detail).into(),
                category: (*category).into(),
                ext: String::new(),
            })
            .collect(),
    };
    let clients = maker.clients()?;
    let [carmen, diego, isabel, _] = &clients[..] else {
        return Err("Faltan clientes en los datos de ejemplo".into());
    };
    let projects = vec![
        maker.project(
            carmen,
            "Pintar la panadería",
            3,
            -25,
            &[("Proteger el mobiliario", true), ("Dos manos", true)],
        ),
        maker.project(
            diego,
            "Suelo y pintura de la librería",
            1,
            6,
            &[
                ("Retirar el suelo viejo", true),
                ("Colocar el laminado", true),
                ("Pintar", false),
                ("Repasar rodapiés", false),
            ],
        ),
        maker.project(
            isabel,
            "Baño de Isabel",
            0,
            28,
            &[("Pedir los azulejos", false), ("Elegir la mampara", false)],
        ),
    ];
    let bills = vec![
        maker.bill(
            carmen,
            1,
            24,
            6,
            &[(50, 24, "Transferencia"), (50, 9, "Transferencia")],
        ),
        maker.bill(diego, 2, 16, 14, &[(50, 15, "Transferencia")]),
    ];
    let mut cards = maker.leads()?;
    cards.extend(maker.deals()?);
    cards.extend(clients);
    Ok(Set {
        products: maker.products,
        cards,
        projects,
        bills,
    })
}
