//! Acciones del panel de CRM: vincular, dar de alta, apuntar y guardar adjuntos.
use super::*;
use files::Withheld;

choices! {
    /// Lo que se puede hacer con la ficha desde un mensaje abierto.
    pub(super) enum LinkOp {
        Link = "vincular",
        Unlink = "desvincular",
        /// Dar de alta a quien escribe.
        Lead = "lead",
        Task = "tarea",
        Deal = "oportunidad",
        /// Nota interna de la conversación.
        Note = "nota",
        /// Guardar un adjunto en un proyecto.
        Keep = "guardar",
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Act {
    op: LinkOp,
    pub(super) m: u64,
    pub(super) volver: String,
    ficha: u64,
    busca: String,
    nombre: String,
    empresa: String,
    telefono: String,
    oportunidad: String,
    texto: String,
    fecha: String,
    importe: String,
    adjunto: usize,
    proyecto: String,
}
/// Vincula a la ficha toda la conversación (los mensajes de esa cuenta que la persona ve).
fn bind(me: &Me, m: &Msg, contact: Option<u64>, link: u8) -> usize {
    let ids: Vec<u64> = store()
        .msgs(&store().thread(m.thread))
        .unwrap_or_default()
        .into_iter()
        .filter(|x| x.account == m.account && (x.id == m.id || me.may(Do::Mark, x)))
        .map(|x| x.id)
        .collect();
    store()
        .edit_many(&ids, |x| {
            x.contact = contact;
            x.link = link
        })
        .map_or(0, |v| v.len())
}
/// Vincula a la ficha recién creada los demás correos de la misma cuenta cuya dirección
/// (remitente, o destinatario en los enviados) es exactamente la de la ficha.
fn same_address(me: &Me, m: &Msg, address: &str, contact: u64) -> usize {
    let address = address.trim().to_ascii_lowercase();
    if address.is_empty() {
        return 0;
    }
    let mut ids = vec![];
    store().scan(|r| {
        if r.account == m.account && r.contact == 0 && r.thread != m.thread {
            ids.push(r.id)
        }
        ids.len() < 5000
    });
    let ids: Vec<u64> = store()
        .msgs(&ids)
        .unwrap_or_default()
        .into_iter()
        .filter(|x| {
            x.link == 0
                && x.contact.is_none()
                && me.may(Do::Mark, x)
                && other(x).a.eq_ignore_ascii_case(&address)
        })
        .map(|x| x.id)
        .collect();
    store()
        .edit_many(&ids, |x| {
            x.contact = Some(contact);
            x.link = 1
        })
        .map_or(0, |v| v.len())
}
/// La acción pedida, sobre un mensaje que la persona puede ver.
struct Job<'a> {
    db: &'a Database,
    me: &'a Me,
    m: &'a Msg,
    who: store::Addr,
    f: &'a Act,
}
/// Lo que se le dice a la persona al volver o, si no se ha podido ni intentar, el rechazo.
pub(super) type Said = Result<String, Refusal>;
/// Hace lo que se pide desde el panel. Cada acción vuelve a comprobar el permiso sobre el mensaje
/// y, a través de `change`, sobre la ficha.
pub(super) async fn carry_out(db: &Database, me: &Me, m: &Msg, f: &Act) -> Said {
    let job = Job {
        db,
        me,
        m,
        who: other(m),
        f,
    };
    match f.op {
        LinkOp::Link => job.link(),
        LinkOp::Unlink => job.unlink(),
        LinkOp::Lead => job.lead(),
        LinkOp::Task => job.follow_up(),
        LinkOp::Deal => job.deal(),
        LinkOp::Note => job.note(),
        LinkOp::Keep => job.keep_file().await,
        LinkOp::Unknown => Err(Refusal::Invalid),
    }
}
impl Job<'_> {
    fn log(&self, action: org::Action, target: String, before: &str, after: String) {
        org::record(
            self.db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(action, target).change(before, after),
        )
    }
    fn link(&self) -> Said {
        if !self.me.may(Do::Mark, self.m) {
            return Err(Refusal::Forbidden);
        }
        let id = if self.f.ficha != 0 {
            self.f.ficha
        } else {
            match self.search().as_slice() {
                [one] => *one,
                [] => return Ok("Ninguna ficha coincide con esa búsqueda".into()),
                many => {
                    return Ok(format!(
                        "{} fichas coinciden: escribe el nombre completo o el correo",
                        many.len()
                    ));
                }
            }
        };
        if !self.me.people.contains_key(&id) {
            return Err(Refusal::Missing);
        }
        let n = bind(self.me, self.m, Some(id), 2);
        self.log(
            org::Action::MailLink,
            format!("Ficha {id}"),
            "",
            format!(
                "Vinculados a mano: {} de {}",
                count(n, "mensaje"),
                self.who.a
            ),
        );
        Ok("Conversación vinculada a la ficha".into())
    }
    /// Fichas que la persona ve y coinciden con lo que ha escrito.
    fn search(&self) -> Vec<u64> {
        let q = search::Query::new(&self.f.busca);
        self.me
            .people
            .iter()
            .filter(|(_, c)| {
                !q.is_empty()
                    && c.stage != Stage::Archived
                    && q.finds(&[&c.name, &c.company, &c.email])
            })
            .map(|(id, _)| *id)
            .collect()
    }
    fn unlink(&self) -> Said {
        if !self.me.may(Do::Mark, self.m) {
            return Err(Refusal::Forbidden);
        }
        let before = self
            .m
            .contact
            .map_or(String::new(), |c| format!("Ficha {c}"));
        let n = bind(self.me, self.m, None, 3);
        self.log(
            org::Action::MailUnlink,
            before.clone(),
            &before,
            format!("Desvinculados: {}", count(n, "mensaje")),
        );
        Ok("Conversación desvinculada. El historial de la ficha se conserva".into())
    }
    fn lead(&self) -> Said {
        let (f, who) = (self.f, &self.who);
        if !self.me.may(Do::Create, self.m) || who.a.is_empty() {
            return Err(Refusal::Forbidden);
        }
        let made = change(
            self.db,
            Action {
                op: Op::Create,
                name: f.nombre.trim().into(),
                email: who.a.clone(),
                company: f.empresa.trim().into(),
                phone: f.telefono.trim().into(),
                ..Default::default()
            },
        );
        let id = match made {
            Ok(id) => id,
            Err(e) => return Ok(e),
        };
        bind(self.me, self.m, Some(id), 2);
        // El resto de sus correos, por dirección exacta (nunca por nombre ni
        // por dominio) y solo los que nadie ha vinculado ni desvinculado.
        let earlier = same_address(self.me, self.m, &who.a, id);
        if f.oportunidad == "1" && !self.m.subject.trim().is_empty() {
            let _ = change(
                self.db,
                Action {
                    op: Op::Deal,
                    id,
                    text: self.m.subject.chars().take(140).collect(),
                    ..Default::default()
                },
            );
        }
        self.log(
            org::Action::MailLead,
            format!("Ficha {id}"),
            "",
            if earlier == 0 {
                format!("Lead creado desde un correo de {}", who.a)
            } else {
                format!(
                    "Lead creado desde un correo de {}, y vinculado lo anterior de esa dirección: {}",
                    who.a,
                    count(earlier, "correo")
                )
            },
        );
        Ok(nivel::say("Lead creado y vinculado a la conversación"))
    }
    fn follow_up(&self) -> Said {
        let action = Action {
            op: Op::Task,
            text: self.f.texto.trim().into(),
            date: self.f.fecha.clone(),
            ..Default::default()
        };
        self.add(action, org::Action::MailTask, "Seguimiento creado")
    }
    fn deal(&self) -> Said {
        let action = Action {
            op: Op::Deal,
            text: self.f.texto.trim().into(),
            price: self.f.importe.clone(),
            ..Default::default()
        };
        self.add(action, org::Action::MailDeal, "Oportunidad creada")
    }
    /// Añade algo a la ficha vinculada, si la persona la ve.
    fn add(&self, action: Action, event: org::Action, what: &str) -> Said {
        let Some(id) = self.m.contact.filter(|id| self.me.people.contains_key(id)) else {
            return Err(Refusal::Missing);
        };
        if let Err(e) = change(self.db, Action { id, ..action }) {
            return Ok(e);
        }
        self.log(
            event,
            format!("Ficha {id}"),
            "",
            format!("{what} desde un correo de {}", self.who.a),
        );
        Ok(format!("{what} en la ficha"))
    }
    fn note(&self) -> Said {
        let note: String = self.f.texto.trim().chars().take(1000).collect();
        if !self.me.may(Do::Mark, self.m) || note.is_empty() {
            return Err(Refusal::Forbidden);
        }
        let line = format!(
            "{} · {} · {note}",
            chrono::Local::now().format("%d/%m/%Y %H:%M"),
            org::name_of(&self.me.login)
        );
        let kept = store().edit_body(self.m.id, |b| {
            if b.notes.len() < 50 {
                b.notes.push(line)
            }
        });
        if let Err(e) = kept {
            return Ok(e);
        }
        // Queda constancia de que se anotó, no del texto de la nota.
        self.log(
            org::Action::MailNote,
            format!("Mensaje {}", self.m.id),
            "",
            "Nota interna añadida a la conversación".into(),
        );
        Ok("Nota interna guardada".into())
    }
    /// Con el mismo control que su descarga: del proyecto se puede bajar.
    async fn keep_file(&self) -> Said {
        if !self.me.may(Do::Save, self.m) {
            return Err(Refusal::Forbidden);
        }
        let got = files::deliver(self.db, self.me, self.m.id, self.f.adjunto).await;
        let (att, data) = match got {
            Ok(x) => x,
            Err(Withheld::Refused(why)) => return Err(why),
            Err(Withheld::Unavailable(e)) => return Ok(e),
            Err(Withheld::Quarantined { name, risk }) => {
                return Ok(format!(
                    "«{name}» está en cuarentena y no se guarda: {risk}"
                ));
            }
        };
        let name = files::safe_name(&att.name);
        let kept = kanban::add_file(
            self.db,
            &self.f.proyecto,
            None,
            name.clone(),
            &data,
            "Archivo guardado desde el correo",
        );
        if kept.is_err() {
            return Ok("No se ha podido guardar: revisa el tipo (PDF, JPG o PNG), el tamaño (5 MB) y el límite de 12 archivos del proyecto".into());
        }
        self.log(
            org::Action::MailKeep,
            format!("Proyecto {}", self.f.proyecto),
            "",
            format!("{name} · de {}", self.who.a),
        );
        Ok("Adjunto guardado en el proyecto".into())
    }
}
