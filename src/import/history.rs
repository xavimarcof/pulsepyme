//! Historial de importaciones y facturación histórica: qué hay guardado de cada importación, su
//! informe y la búsqueda de facturas.
use super::analysis::{ACCOUNTS, Outcome};
use super::apply;
use super::fields::Kind;
use super::records::{self, BATCHES, Batch, Changed, Entry, JOURNALS, Journal, Line, PAST, Past};
use super::sheets::{Col, Table, V};
use crate::*;
use perms::{A, M};
use std::collections::{HashMap, HashSet};

mod pages;
pub use pages::{batch, forget, history, hub, past_page, report_file, undo, undo_page};

// ── Qué importaciones puede abrir cada persona, y qué lee en ellas ──

/// Lo que se escribe en lugar de un dato que la persona no puede ver.
const HIDDEN: &str = "—";

fn kind_of(b: &Batch) -> Kind {
    b.kind().unwrap_or(Kind::Clients)
}
/// ¿Alcanza `scope`, el permiso de ver cada módulo, a todos los registros de este tipo?
fn whole(kind: Kind, scope: impl Fn(M) -> u8) -> bool {
    let modules: &[M] = match kind {
        // Una ficha es de un módulo o de otro según su fase.
        Kind::Clients => &[M::Contactos, M::Leads],
        Kind::Products => &[M::Catalogo],
        Kind::Deals => &[M::Contactos, M::Leads, M::Oportunidades],
        Kind::Projects => &[M::Proyectos],
        Kind::Invoices => &[M::Facturacion],
    };
    modules.iter().all(|m| scope(*m) == perms::ALL)
}
/// ¿Ve la persona todos los registros de este tipo, sean de quien sean?
fn sees_all(kind: Kind) -> bool {
    whole(kind, |m| team::scope(m, A::Ver))
}
/// ¿Puede abrir esta importación? Junta registros de cualquiera, así que hay que verlos todos. La
/// que ha hecho uno mismo se abre mientras se puedan importar esos datos: el archivo era suyo.
pub(super) fn opens(b: &Batch) -> bool {
    let kind = kind_of(b);
    // En la vista previa «uno mismo» es otra persona: decide lo que alcanza quien mira.
    let observer = team::grant().and_then(|g| g.observer.clone());
    sees_all(kind)
        || b.by == team::actor()
            && import::kind_may(kind)
            && observer.is_none_or(|o| whole(kind, |m| o.scope(m, A::Ver)))
}
/// ¿Puede deshacer importaciones de este tipo? También cambia y borra registros: además de «Restaurar», hay
/// que poder importarlos.
pub(super) fn undoes(kind: Kind) -> bool {
    team::can(M::Datos, A::Restaurar) && import::kind_may(kind)
}
/// ¿Ve todos los datos que puede traer una fila de este tipo?
fn reads_all(kind: Kind) -> bool {
    let see = |key| records::visible(kind, key);
    match kind {
        Kind::Products => true,
        Kind::Clients => see("tax") && see("notes"),
        Kind::Deals => see("tax") && see("notes") && team::sums(M::Oportunidades),
        Kind::Invoices => see("tax") && see("notes") && see("total"),
        // El coste y el presupuesto de un proyecto no se guardan en el diario y `visible` no los
        // conoce, pero un aviso puede citarlos.
        Kind::Projects => see("tax") && team::sums(M::Proyectos),
    }
}
/// Deja en el diario solo lo que la persona puede leer.
fn trim(b: &Batch, j: &mut Journal) {
    // Los avisos citan lo que traía el archivo: un NIF mal escrito, dos importes que no cuadran.
    // Quien lo subió ya lo conoce; a los demás, lo que no ven en el CRM tampoco les llega por aquí.
    let own = b.by == team::actor() && !team::preview();
    if !own && !reads_all(kind_of(b)) {
        for l in &mut j.lost {
            l.notes = vec![HIDDEN.into()]
        }
        // Estas filas no se leyeron: su nombre puede ser cualquier celda.
        let unread = [Outcome::Excluded, Outcome::Ignored].map(Outcome::left_out);
        for l in &mut j.rows {
            if unread.contains(&Some(l.status.as_str())) {
                l.label = HIDDEN.into()
            }
            if !l.notes.is_empty() {
                l.notes = vec![HIDDEN.into()]
            }
        }
    }
    // Las cuentas del equipo, solo a quien ya las tiene: en «Usuarios» o al elegir un responsable.
    if !team::can(M::Usuarios, A::Ver) && !import::assigns(kind_of(b)) {
        for note in j.rows.iter_mut().flat_map(|l| &mut l.notes) {
            if let Some(i) = note.find(ACCOUNTS) {
                note.truncate(i)
            }
        }
    }
    soften(&mut j.kept)
}
/// Calla el importe de las oportunidades que son de fichas a las que no llega el permiso de verlos.
fn hush(db: &Database, j: &mut Journal) {
    let all = team::scope(M::Oportunidades, A::Ver) == perms::ALL && team::sums(M::Oportunidades);
    if all || j.changed.iter().all(|c| c.t != Entry::Deal) {
        return;
    }
    let priced: HashSet<String> = stored_contacts(db)
        .unwrap_or_default()
        .iter()
        .filter(|c| team::priced(M::Oportunidades, c))
        .map(|c| c.id.to_string())
        .collect();
    for c in &mut j.changed {
        if c.t != Entry::Deal || priced.contains(&c.id) {
            continue;
        }
        for (_, before, after) in c.fields.iter_mut().filter(|f| records::is_money(&f.0)) {
            (*before, *after) = (HIDDEN.into(), HIDDEN.into())
        }
    }
}
/// Explica por qué se conservan unos registros sin decir que tienen proyectos o facturas a quien no
/// ve los de toda la empresa.
fn soften(kept: &mut [Line]) {
    if sees_all(Kind::Projects) && sees_all(Kind::Invoices) {
        return;
    }
    for why in kept.iter_mut().flat_map(|l| &mut l.notes) {
        if why == apply::LINKED {
            *why = "Tiene otros registros asociados y se conserva.".into()
        }
    }
}
/// Qué cambió la importación en un registro, campo a campo. `pair` escribe el valor que había y el
/// importado; de un campo que la persona no ve en el CRM solo sale el nombre.
fn changes(c: &Changed, pair: impl Fn(&str, &str) -> String) -> Vec<String> {
    let kind = c.t.kind();
    c.fields
        .iter()
        .map(|(k, before, after)| {
            // Un correo pendiente de revisión, como en la ficha, solo lo lee quien lo revisa.
            let mine = k != "pending_email" || team::owner();
            let hushed = records::is_money(k) && before == HIDDEN;
            let values = if mine && !hushed && records::visible(kind, k) {
                pair(&records::shown(k, before), &records::shown(k, after))
            } else {
                HIDDEN.into()
            };
            format!("{}: {values}", records::label(kind, k))
        })
        .collect()
}

/// Las importaciones que la persona puede abrir, de la última a la primera. Las demás no existen
/// para ella: ni su archivo, ni su autor, ni sus recuentos.
fn batches(db: &Database) -> Vec<Batch> {
    let mut list: Vec<Batch> = records::list(db, BATCHES).unwrap_or_default();
    list.retain(opens);
    list.reverse();
    list
}
/// Una importación que la persona puede abrir y lo que puede leer de su diario.
fn load(db: &Database, id: u64) -> Option<(Batch, Journal)> {
    let b: Batch = records::one(db, BATCHES, id).ok()??;
    if !opens(&b) {
        return None;
    }
    let mut j: Journal = records::one(db, JOURNALS, id).ok()?.unwrap_or_default();
    trim(&b, &mut j);
    hush(db, &mut j);
    Some((b, j))
}
/// Informe de una importación: una línea por fila del archivo.
fn report(b: &Batch, j: &Journal) -> Table {
    let mut rows: Vec<(u32, Vec<V>)> = vec![];
    let mut push = |row: u32, result: &str, what: &str, label: &str, detail: String| {
        rows.push((
            row,
            vec![
                V::Int(i64::from(row)),
                V::text(result),
                V::text(what),
                V::text(label),
                V::text(&detail),
            ],
        ))
    };
    // Lo que no entró de una fila va en la línea de su registro o, si ya no la hay, en una suya.
    let mut lost: HashMap<u32, String> = j
        .lost
        .iter()
        .map(|l| (l.row, format!("No importado · {}", l.notes.join("; "))))
        .collect();
    // Una fila puede crear dos: el cliente que faltaba y lo que se le asocia, que va después.
    let last: HashMap<u32, usize> = (j.made.iter().enumerate())
        .map(|(i, m)| (m.row, i))
        .collect();
    for (i, m) in j.made.iter().enumerate() {
        let detail = if last[&m.row] == i {
            lost.remove(&m.row)
        } else {
            None
        };
        push(
            m.row,
            "Creado",
            m.t.name(),
            &m.label,
            detail.unwrap_or_default(),
        )
    }
    for c in &j.changed {
        let mut detail = changes(c, |before, after| format!("«{before}» → «{after}»"));
        detail.extend(lost.remove(&c.row));
        push(
            c.row,
            "Actualizado",
            c.t.name(),
            &c.label,
            detail.join("; "),
        )
    }
    for l in &j.lost {
        if let Some(detail) = lost.remove(&l.row) {
            push(l.row, "Importada sin algún dato", "", &l.label, detail)
        }
    }
    for l in &j.rows {
        push(l.row, &l.status, "", &l.label, l.notes.join(" "))
    }
    for l in &j.kept {
        push(
            l.row,
            "Conservado al deshacer",
            &l.status,
            &l.label,
            l.notes.join(" "),
        )
    }
    rows.sort_by_key(|r| r.0);
    let _ = b;
    Table {
        name: "Informe".into(),
        cols: [
            ("Fila", 8.0),
            ("Resultado", 30.0),
            ("Tipo", 18.0),
            ("Registro", 40.0),
            ("Detalle", 90.0),
        ]
        .iter()
        .map(|(t, w)| Col {
            title: (*t).into(),
            width: *w,
        })
        .collect(),
        rows: rows.into_iter().map(|r| r.1).collect(),
        totals: false,
    }
}

// ── Facturación histórica ────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct PastFilter {
    q: String,
    lote: u64,
    estado: String,
    p: usize,
}
impl PastFilter {
    fn apply<'a>(&self, all: &'a [Past]) -> Vec<&'a Past> {
        let q = search::Query::new(&self.q);
        // Lo que la persona no ve tampoco se busca: que saliera la factura se lo confirmaría.
        let (tax, notes) = (
            team::shows(perms::Field::Fiscal),
            team::shows(perms::Field::Notas),
        );
        all.iter()
            .filter(|p| self.lote == 0 || p.batch == self.lote)
            .filter(|p| self.estado.is_empty() || p.state.text() == self.estado)
            .filter(|p| {
                let notes = if notes { p.notes.as_str() } else { "" };
                let tax = if tax { p.tax.as_str() } else { "" };
                q.finds_with(&[&p.reference(), &p.name, notes], &[], &[tax])
            })
            .collect()
    }
}
pub fn past(db: &Database) -> Vec<Past> {
    let mut list: Vec<Past> = records::list(db, PAST).unwrap_or_default();
    list.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    list
}
/// Clientes a los que llega este permiso de Facturación, como en Cobros. `None`, a todos: solo entonces
/// alcanza también a las facturas que no tienen ficha.
fn clients(db: &Database, a: A) -> Option<HashSet<u64>> {
    (team::scope(M::Facturacion, a) != perms::ALL).then(|| {
        dashboard::work::billable(db, M::Facturacion, a)
            .unwrap_or_default()
            .iter()
            .map(|c| c.id)
            .collect()
    })
}
/// Las que alcanza la persona, según quién lleva la ficha de su cliente.
fn reachable(db: &Database) -> Vec<Past> {
    let mut list = past(db);
    if let Some(own) = clients(db, A::Ver) {
        list.retain(|p| own.contains(&p.client))
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use perms::Field;
    use team::Principal;

    /// Ana, con estos permisos y estos datos ocultos.
    fn ana(cells: &[(M, &[A], u8)], hidden: &[Field]) -> perms::Grant {
        let mut g = perms::Grant {
            login: "ana".into(),
            hidden: hidden.iter().fold(0, |acc, f| acc | f.bit()),
            ..Default::default()
        };
        g.cells.set(M::Datos, A::Ver, perms::ALL);
        g.cells.set(M::Datos, A::Importar, perms::ALL);
        for (m, acts, scope) in cells {
            for a in *acts {
                g.cells.set(*m, *a, *scope)
            }
        }
        g
    }
    fn como<T>(g: perms::Grant, f: impl FnOnce() -> T) -> T {
        team::USER.sync_scope(Principal::User(Arc::new(g)), f)
    }
    fn lote(kind: Kind, by: &str) -> Batch {
        Batch {
            kind: kind.slug().into(),
            by: by.into(),
            ..Default::default()
        }
    }
    /// Los tipos de datos cuyas importaciones, hechas por `by`, puede abrir la persona.
    fn abre(by: &str) -> Vec<Kind> {
        let all = Kind::ALL.into_iter();
        all.filter(|k| opens(&lote(*k, by))).collect()
    }
    const V: &[A] = &[A::Ver];
    const VI: &[A] = &[A::Ver, A::Importar];
    const VIM: &[A] = &[A::Ver, A::Importar, A::Importes];

    #[test]
    fn cada_importacion_se_abre_a_quien_ve_todos_sus_registros_o_la_ha_hecho() {
        use Kind::*;
        for (rol, tipos) in [
            (perms::OWNER, Kind::ALL.to_vec()),
            (perms::ADMIN, Kind::ALL.to_vec()),
            ("director-comercial", Kind::ALL.to_vec()),
            ("facturacion", vec![Products, Invoices]),
            ("responsable-proyectos", vec![Projects]),
            ("marketing", vec![Clients, Deals]),
            (perms::SALES, vec![]),
        ] {
            let visto = team::USER.sync_scope(Principal::role("eva", rol), || abre("otra"));
            assert_eq!(visto, tipos, "{rol}");
        }
        // Quien solo importa lo suyo abre lo que ha importado, pero no lo de otra persona.
        let propias = || ana(&[(M::Contactos, VI, perms::OWN)], &[]);
        como(propias(), || {
            assert_eq!(abre("ana"), [Clients]);
            assert_eq!(abre("otra"), []);
        });
        // Ver todas las fichas no basta si las que aún son leads quedan fuera.
        como(ana(&[(M::Contactos, V, perms::ALL)], &[]), || {
            assert_eq!(abre("otra"), []);
        });
        // En la vista previa de Ana manda también lo que alcanza quien mira.
        let vista = |observer| perms::Grant {
            preview: Some("Eva".into()),
            observer: Some(Box::new(observer)),
            ..propias()
        };
        como(vista(propias()), || assert_eq!(abre("ana"), []));
        let todas = ana(&[(M::Contactos, V, 5), (M::Leads, V, 5)], &[]);
        como(vista(todas), || assert_eq!(abre("ana"), [Clients]));
        // Sin persona no se abre nada.
        assert_eq!(abre(""), []);
    }
    #[test]
    fn deshace_quien_restaura_y_podria_importar_esos_datos() {
        let puede = || {
            let all = Kind::ALL.into_iter();
            all.filter(|k| undoes(*k)).collect::<Vec<_>>()
        };
        for (rol, tipos) in [
            (perms::OWNER, Kind::ALL.to_vec()),
            (perms::ADMIN, Kind::ALL.to_vec()),
            ("director-comercial", vec![]),
            ("facturacion", vec![]),
            ("marketing", vec![]),
        ] {
            let deshace = team::USER.sync_scope(Principal::role("eva", rol), puede);
            assert_eq!(deshace, tipos, "{rol}");
        }
        let restaura: (M, &[A], u8) = (M::Datos, &[A::Restaurar], perms::ALL);
        como(ana(&[restaura, (M::Leads, VI, 5)], &[]), || {
            assert_eq!(puede(), [Kind::Clients])
        });
        como(ana(&[restaura, (M::Contactos, V, 5)], &[]), || {
            assert_eq!(puede(), [])
        });
    }
    #[test]
    fn las_cuentas_del_equipo_solo_salen_a_quien_ya_las_tiene() {
        let nota = "Responsable: «x» no corresponde a ninguna cuenta del equipo.";
        let lee = |g: perms::Grant, by: &str| {
            let mut j = Journal {
                rows: vec![Line {
                    notes: vec![format!(
                        "{nota}{ACCOUNTS}rosa@example.org, luis@example.org."
                    )],
                    ..Default::default()
                }],
                ..Default::default()
            };
            como(g, || trim(&lote(Kind::Clients, by), &mut j));
            j.rows.remove(0).notes.remove(0)
        };
        for by in ["ana", "otra"] {
            assert_eq!(lee(ana(&[(M::Contactos, VI, 5)], &[]), by), nota);
            let asigna: &[A] = &[A::Ver, A::Asignar];
            for cell in [(M::Usuarios, V, 5), (M::Contactos, asigna, 5)] {
                assert!(lee(ana(&[cell], &[]), by).contains("rosa@example.org"));
            }
        }
    }
    #[test]
    fn los_valores_de_un_campo_oculto_no_salen_de_los_cambios() {
        let cambio = |t, fields: &[(&str, &str, &str)]| Changed {
            t,
            fields: fields
                .iter()
                .map(|(k, a, b)| (k.to_string(), a.to_string(), b.to_string()))
                .collect(),
            ..Default::default()
        };
        let lee = |c: &Changed| changes(c, |a, b| format!("{a} → {b}")).join(" · ");
        let factura = cambio(
            records::Entry::Invoice,
            &[
                ("tax", "", "B12345674"),
                ("paid", "0", "12100"),
                ("state", "Pendiente", "Cobrada"),
                ("notes", "Aplazada", ""),
            ],
        );
        let ficha = cambio(records::Entry::Contact, &[("city", "Lugo", "Vigo")]);
        let correo = [("pending_email", "a@example.org", "b@example.org")];
        let correo = cambio(records::Entry::Contact, &correo);
        let propone = "Correo pendiente de revisión: ";
        como(ana(&[(M::Contactos, V, perms::ALL)], &[]), || {
            assert_eq!(lee(&correo), format!("{propone}—"))
        });
        let dueña = Principal::owner("eva");
        let visto = team::USER.sync_scope(dueña, || lee(&correo));
        assert_eq!(visto, format!("{propone}a@example.org → b@example.org"));
        let todo = ana(&[(M::Facturacion, VIM, perms::ALL)], &[]);
        como(todo, || {
            assert_eq!(
                lee(&factura),
                "NIF del cliente:  → B12345674 · Importe cobrado: 0,00 € → 121,00 € · Estado de cobro: Pendiente → Cobrada · Observaciones: Aplazada → "
            );
            assert_eq!(lee(&ficha), "Ciudad: Lugo → Vigo");
        });
        let poco = [(M::Facturacion, V, perms::ALL)];
        como(ana(&poco, &[Field::Fiscal, Field::Notas]), || {
            assert_eq!(
                lee(&factura),
                "NIF del cliente: — · Importe cobrado: — · Estado de cobro: Pendiente → Cobrada · Observaciones: —"
            );
            assert_eq!(lee(&ficha), "Ciudad: —");
        });
    }
    #[test]
    fn los_avisos_de_un_archivo_ajeno_no_citan_datos_ocultos() {
        let linea = |status: &str, label: &str, note: &str| Line {
            row: 2,
            status: status.into(),
            label: label.into(),
            notes: vec![note.into()],
        };
        let diario = || Journal {
            rows: vec![
                linea(
                    "Sin importar · con errores",
                    "Bar Sol",
                    "NIF/CIF: «123» no vale.",
                ),
                linea("Excluida", "12345678Z", "Excluida a mano."),
            ],
            lost: vec![linea("", "Bar Luna", "NIF/CIF: 456")],
            kept: vec![linea("Contacto", "Bar Sol", apply::LINKED)],
            ..Default::default()
        };
        let leido = |g: perms::Grant, by: &str| {
            let mut j = diario();
            como(g, || trim(&lote(Kind::Clients, by), &mut j));
            [&j.rows[0], &j.rows[1], &j.lost[0], &j.kept[0]]
                .map(|l| format!("{} · {}", l.label, l.notes[0]))
        };
        let igual = [
            "Bar Sol · NIF/CIF: «123» no vale.",
            "12345678Z · Excluida a mano.",
            "Bar Luna · NIF/CIF: 456",
        ];
        let conservado = "Bar Sol · Tiene otros registros asociados y se conserva.";
        let marketing = || ana(&[(M::Leads, VI, 5), (M::Contactos, V, 5)], &[Field::Fiscal]);
        let visto = leido(marketing(), "otra");
        assert_eq!(visto, ["Bar Sol · —", "— · —", "Bar Luna · —", conservado]);
        // Quien subió el archivo ya sabe lo que traía.
        let visto = leido(marketing(), "ana");
        assert_eq!(visto, [igual[0], igual[1], igual[2], conservado]);
        // Con todo a la vista no cambia nada.
        let todo = ana(&[(M::Proyectos, V, 5), (M::Facturacion, V, 5)], &[]);
        let motivo = format!("Bar Sol · {}", apply::LINKED);
        assert_eq!(leido(todo, "otra"), [igual[0], igual[1], igual[2], &motivo]);
    }
    #[test]
    fn lo_que_no_entro_de_una_fila_va_en_la_linea_de_su_registro() {
        let hecho = |t, row, label: &str| records::Made {
            t,
            row,
            label: label.into(),
            ..Default::default()
        };
        let perdido = |row, label: &str, note: &str| Line {
            row,
            label: label.into(),
            notes: vec![note.into()],
            ..Default::default()
        };
        use records::Entry;
        let diario = Journal {
            // La fila 2 crea el cliente que faltaba y su oportunidad.
            made: vec![
                hecho(Entry::Contact, 2, "Bar Sol"),
                hecho(Entry::Deal, 2, "Web · Bar Sol"),
            ],
            changed: vec![Changed {
                t: Entry::Contact,
                row: 3,
                label: "Bar Luna".into(),
                fields: vec![("name".into(), "Luna".into(), "Bar Luna".into())],
                ..Default::default()
            }],
            lost: vec![
                perdido(2, "Web", "Importe estimado: mil"),
                perdido(3, "Bar Luna", "Teléfono: no"),
                // Una fila que solo añade tareas a un proyecto no tiene registro propio.
                perdido(4, "Obra", "Horas: muchas"),
            ],
            ..Default::default()
        };
        let tabla = report(&lote(Kind::Clients, "ana"), &diario);
        let filas: Vec<String> = String::from_utf8(super::super::sheets::csv(&tabla))
            .unwrap()
            .lines()
            .skip(1)
            .map(|l| l.replace('"', ""))
            .collect();
        assert_eq!(
            filas,
            [
                "2;Creado;Contacto;Bar Sol;",
                "2;Creado;Oportunidad;Web · Bar Sol;No importado · Importe estimado: mil",
                "3;Actualizado;Contacto;Bar Luna;Nombre: «Luna» → «Bar Luna»; No importado · Teléfono: no",
                "4;Importada sin algún dato;;Obra;No importado · Horas: muchas",
            ]
        );
    }
    #[test]
    fn el_historico_no_se_busca_por_lo_que_no_se_ve() {
        let todas = [Past {
            number: "7".into(),
            name: "Bar Sol".into(),
            tax: "B12345674".into(),
            notes: "Aplazada a marzo".into(),
            ..Default::default()
        }];
        let busca = |hidden: &[Field]| {
            como(ana(&[(M::Facturacion, V, perms::ALL)], hidden), || {
                ["bar sol", "B12345674", "marzo"].map(|q| {
                    let f = PastFilter {
                        q: q.into(),
                        ..Default::default()
                    };
                    !f.apply(&todas).is_empty()
                })
            })
        };
        assert_eq!(busca(&[]), [true, true, true]);
        assert_eq!(busca(&[Field::Fiscal]), [true, false, true]);
        assert_eq!(busca(&[Field::Notas]), [true, true, false]);
    }
}
