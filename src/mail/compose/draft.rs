//! Borradores: cómo empieza una respuesta, un reenvío o un correo nuevo, y cómo se guarda lo
//! que llega del formulario. Aquí no se envía nada.
use super::*;
use again::original;
use dashboard::facturas::archive::{self, Paper};

/// Firma que se añade al empezar a escribir: la de la persona, si no la de la cuenta y, si
/// tampoco, la de la empresa.
fn signature(login: &str, a: &Account) -> String {
    let own = store().meta(&format!("firma|{login}")).unwrap_or_default();
    if !own.trim().is_empty() {
        own
    } else if !a.signature.trim().is_empty() {
        a.signature.clone()
    } else {
        settings().signature
    }
}
/// El contenido del mensaje original, tal como se cita.
pub(super) fn quoted(m: &Msg) -> String {
    let b = store().body(m.id).unwrap_or_default();
    let inner = if b.html.trim().is_empty() {
        clean::typed_html(&b.text)
    } else {
        // Se cita el contenido saneado y sin imágenes externas.
        clean::compose_html(&clean::safe_html(&b.html, m.id, &[], false).html)
    };
    // Recorte: una cita enorme no debe convertir el borrador en un mensaje de varios MB.
    let inner: String = if inner.len() > 200_000 {
        clean::typed_html(
            &clean::html_text(&inner)
                .chars()
                .take(20_000)
                .collect::<String>(),
        )
    } else {
        inner
    };
    inner
}
pub(super) fn re(prefix: &str, subject: &str) -> String {
    let s = subject.trim();
    let low = s.to_lowercase();
    let has = match prefix {
        "Re" => low.starts_with("re:"),
        _ => low.starts_with("rv:") || low.starts_with("fw:") || low.starts_with("fwd:"),
    };
    if has {
        s.to_owned()
    } else {
        format!("{prefix}: {s}")
    }
}
/// Un correo que se empieza a escribir. Su contenido inicial lo compone la pantalla.
pub(super) struct Start {
    pub(super) o: Out,
    pub(super) signature: String,
    /// El mensaje al que responde o que reenvía.
    pub(super) origin: Option<Msg>,
    /// Los párrafos que ya van escritos, si lleva un presupuesto.
    pub(super) letter: Vec<String>,
    /// La respuesta que propone la IA, como texto.
    pub(super) said: String,
}
/// Borrador nuevo a partir de la petición: respuesta, reenvío o correo en blanco.
pub(super) fn start(db: &Database, me: &Me, q: &Open) -> Result<Start, Refusal> {
    let mut o = Out {
        author: me.login.clone(),
        state: OutState::Draft,
        created: now(),
        ..Default::default()
    };
    if q.corregir != 0 {
        let p = past(me, q.corregir).ok_or(Refusal::Missing)?;
        o.account = p.m.account;
        // El alias desde el que salió, si sigue siéndolo.
        let a = me.sender(o.account).ok_or(Refusal::Forbidden)?;
        o.alias = a
            .aliases
            .iter()
            .find(|x| **x == p.m.from.a)
            .cloned()
            .unwrap_or_default();
        o.subject = p.m.subject.clone();
        o.contact = p.m.contact.filter(|id| me.people.contains_key(id));
        o.again = p.m.id;
        o.html = p.html();
        p.address(&mut o);
        return Ok(Start {
            o,
            signature: String::new(),
            origin: None,
            letter: vec![],
            said: String::new(),
        });
    }
    let given = given(db, q);
    let origin = match &given {
        // Contesta al propio mensaje; quien no lo ve o no escribe desde ese buzón, con un correo nuevo.
        Some(_) if answers(me, q.propuesta) => q.propuesta,
        Some(_) => 0,
        None if q.r != 0 => q.r,
        None => q.rv,
    };
    if origin == 0 {
        let mut letter = vec![];
        let signature = if q.presupuesto.is_some() {
            letter = carried::begin(db, &mut o, q)?;
            from(me, q, &mut o, |a| a.caps.send_attachments)?
        } else {
            blank(db, me, q, &mut o)?
        };
        let mut said = String::new();
        if let Some((about, text)) = given {
            o.proposal = q.propuesta;
            o.subject = subject(&about);
            said = text
        }
        return Ok(Start {
            o,
            signature,
            origin: None,
            letter,
            said,
        });
    }
    let m = me
        .msg(origin)
        .filter(|m| me.may(Do::Read, m))
        .ok_or(Refusal::Missing)?;
    let kind = if q.rv != 0 && given.is_none() {
        Kind::Forward
    } else {
        Kind::Reply
    };
    if !may(kind) {
        return Err(Refusal::Forbidden);
    }
    let a = me.sender(m.account).ok_or(Refusal::Forbidden)?;
    o.account = a.id;
    o.origin = m.id;
    o.contact = m.contact;
    if kind == Kind::Forward {
        forward(&m, &mut o);
    } else {
        reply(a, &m, q.todos == 1, &mut o);
    }
    if given.is_some() {
        o.contact = Some(q.ct);
        o.proposal = q.propuesta
    }
    Ok(Start {
        o,
        signature: signature(&me.login, a),
        origin: Some(m),
        letter: vec![],
        said: given.map_or(String::new(), |x| x.1),
    })
}
/// El asunto y el texto que propone la IA, si la persona puede darles salida y nadie lo ha hecho ya.
fn given(db: &Database, q: &Open) -> Option<(String, String)> {
    if q.propuesta == 0 || q.b != 0 {
        return None;
    }
    let c = contacts::find(db, q.ct).ok()?;
    approvals::letter(&c, q.propuesta)
}
/// ¿Puede la persona responder a este mensaje desde el buzón que lo recibió?
fn answers(me: &Me, id: u64) -> bool {
    let m = me.msg(id).filter(|m| !m.outbound() && me.may(Do::Read, m));
    may(Kind::Reply) && m.is_some_and(|m| me.sender(m.account).is_some())
}
fn forward(m: &Msg, o: &mut Out) {
    o.kind = Answer::Forward;
    o.subject = re("RV", &m.subject);
}
fn reply(a: &Account, m: &Msg, all: bool, o: &mut Out) {
    o.kind = if all { Answer::All } else { Answer::Reply };
    o.subject = re("Re", &m.subject);
    // Si escribieron a un alias, la respuesta sale desde ese alias.
    let sent_to = |x: &&Addr| a.aliases.contains(&x.a);
    o.alias = if m.outbound() {
        Some(&m.from).filter(sent_to)
    } else {
        m.to.iter().chain(&m.cc).find(sent_to)
    }
    .map_or(String::new(), |x| x.a.clone());
    address(a, m, all, o);
}
/// Destinatarios de una respuesta: a quien escribió (o a quien pide responder) y, con `all`,
/// los demás participantes, sin las direcciones propias de la cuenta.
fn address(a: &Account, m: &Msg, all: bool, o: &mut Out) {
    if m.outbound() {
        o.to = m.to.clone();
    } else {
        let body = store().body(m.id).unwrap_or_default();
        // Puede pedir que se le responda a más de una dirección.
        o.to = address::read(&body.reply_to).0;
        if o.to.is_empty() {
            o.to = vec![m.from.clone()]
        }
    }
    if all {
        let own = |x: &Addr| x.a == a.address || a.aliases.contains(&x.a);
        for x in m.to.iter().chain(&m.cc) {
            if !own(x) && !o.to.iter().any(|y| y.a == x.a) && !o.cc.iter().any(|y| y.a == x.a) {
                o.cc.push(x.clone())
            }
        }
    }
}
/// Cuenta desde la que sale un correo nuevo, de las que valgan: la que se pida, la personal de quien escribe, la
/// de la empresa o la primera.
fn usual(me: &Me, asked: u64, fits: impl Fn(&Account) -> bool) -> Option<&Account> {
    let of = |id: u64| me.sender(id).filter(|a| fits(a));
    let own = |a: &&Account| a.personal && a.owner == me.login && fits(a);
    of(asked)
        .or_else(|| me.senders.iter().find(own))
        .or_else(|| of(settings().default_account))
        .or_else(|| me.senders.iter().find(|a| fits(a)))
}
/// La pone en el correo y devuelve la firma.
fn from(
    me: &Me,
    q: &Open,
    o: &mut Out,
    fits: impl Fn(&Account) -> bool,
) -> Result<String, Refusal> {
    let a = usual(me, q.c, fits).ok_or(Refusal::Forbidden)?;
    o.account = a.id;
    Ok(signature(&me.login, a))
}
/// Correo en blanco, o dirigido a una ficha o a unas direcciones. Devuelve la firma.
fn blank(db: &Database, me: &Me, q: &Open, o: &mut Out) -> Result<String, Refusal> {
    if !may(Kind::New) {
        return Err(Refusal::Forbidden);
    }
    let signature = from(me, q, o, |_| true)?;
    o.subject = q
        .asunto
        .chars()
        .filter(|c| !c.is_control())
        .take(SUBJECT)
        .collect();
    if q.ct != 0 {
        let c = contacts::find(db, q.ct).map_err(|why| match why {
            contacts::Refusal::Missing => Refusal::Missing,
            contacts::Refusal::Broken => Refusal::Broken,
        })?;
        // La que no vale también se enseña, con lo que le pasa: se corrige aquí.
        address_all(o, &[&c.email]);
        if let [one] = o.to.as_mut_slice() {
            *one = Addr::new(&c.name, &one.a)
        }
        o.contact = Some(c.id);
    } else {
        address_all(o, &[&q.para]);
    }
    Ok(signature)
}
#[derive(Default)]
pub(super) struct Fields {
    pub(super) b: u64,
    pub(super) c: u64,
    pub(super) alias: String,
    pub(super) origen: u64,
    pub(super) tipo: Option<Answer>,
    pub(super) ct: u64,
    /// Presupuesto de esa ficha que lleva el correo.
    pub(super) presupuesto: Option<usize>,
    /// Propuesta de la IA a la que da salida.
    pub(super) propuesta: u64,
    pub(super) para: String,
    pub(super) cc: String,
    pub(super) cco: String,
    pub(super) asunto: String,
    pub(super) html: String,
    pub(super) op: ComposeOp,
    pub(super) cuando: String,
    pub(super) documento: String,
    pub(super) quitar: Option<usize>,
    pub(super) fw: Vec<usize>,
    pub(super) n: String,
    /// Enviado que se corrige y se vuelve a enviar.
    pub(super) corrige: u64,
    /// Cambiar una dirección por la que se propone: «para|pepe@gmial.com|pepe@gmail.com».
    pub(super) cambiar: String,
    /// Direcciones que parecían una errata y ya se han enseñado.
    pub(super) visto: String,
    /// Ficha en la que guardar la dirección corregida.
    pub(super) ficha: u64,
    /// El mensaje viene como texto, sin formato: así se enseña sin JavaScript.
    pub(super) texto: bool,
}
impl Fields {
    pub(super) fn of(pairs: Vec<(String, String)>) -> Fields {
        let mut f = Fields::default();
        for (k, v) in pairs {
            match k.as_str() {
                "b" => f.b = v.parse().unwrap_or(0),
                "n" => {
                    f.n = v
                        .chars()
                        .filter(char::is_ascii_alphanumeric)
                        .take(40)
                        .collect()
                }
                // «3» es la cuenta; «3:ventas@…», uno de sus alias.
                "c" => {
                    let (id, alias) = v.split_once(':').unwrap_or((&v, ""));
                    f.c = id.parse().unwrap_or(0);
                    f.alias = alias.to_owned();
                }
                "origen" => f.origen = v.parse().unwrap_or(0),
                "ct" => f.ct = v.parse().unwrap_or(0),
                "presupuesto" => f.presupuesto = v.parse().ok(),
                "propuesta" => f.propuesta = v.parse().unwrap_or(0),
                "tipo" => f.tipo = Answer::parse(&v),
                "para" => f.para = v,
                "cc" => f.cc = v,
                "cco" => f.cco = v,
                "asunto" => f.asunto = v,
                "html" => f.html = v,
                "op" => f.op = ComposeOp::parse(&v),
                "cuando" => f.cuando = v,
                "documento" => f.documento = v,
                "quitar_adjunto" => f.quitar = v.parse().ok(),
                "fw" => f.fw.extend(v.parse::<usize>().ok()),
                "corrige" => f.corrige = v.parse().unwrap_or(0),
                "cambiar" => f.cambiar = v,
                "visto" => f.visto = v.chars().take(4000).collect(),
                "ficha" => f.ficha = v.parse().unwrap_or(0),
                "texto" => f.texto = v == "1",
                _ => {}
            }
        }
        f
    }
}
/// Formularios nuevos que se están guardando en este instante.
static FRESH: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub(super) struct Turn(String);
impl Drop for Turn {
    fn drop(&mut self) {
        if let Ok(mut v) = FRESH.lock() {
            v.retain(|n| *n != self.0);
        }
    }
}
/// Un formulario sin guardar (`b=0`) lleva una ficha de un solo uso. La primera petición
/// crea el correo; las siguientes con la misma ficha (doble clic, recarga, reintento de red)
/// esperan a que termine y vuelven a ese mismo correo. Sin ficha no se crea nada.
pub(super) async fn claim(me: &Me, f: &mut Fields) -> Result<Option<Turn>, Fault> {
    if f.b != 0 {
        return Ok(None);
    }
    if f.n.len() < 16 {
        return Err(Fault::general(
            Refusal::Rejected,
            "El formulario ha caducado. Vuelve a intentarlo desde aquí",
        ));
    }
    let n = format!("{}:{}", me.login, f.n);
    let mut turn = take_turn(&n);
    for _ in 0..100 {
        if turn.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        turn = take_turn(&n);
    }
    let turn = turn.ok_or_else(|| {
        Fault::general(
            Refusal::Busy,
            "Este correo ya se está guardando. Espera un momento y vuelve a intentarlo",
        )
    })?;
    if let Some(o) = store()
        .outs()
        .map_err(|e| Fault::general(Refusal::Broken, &e))?
        .into_iter()
        .find(|o| o.author == me.login && o.token == f.n)
    {
        f.b = o.id;
    }
    Ok(Some(turn))
}
fn take_turn(n: &str) -> Option<Turn> {
    let mut v = FRESH.lock().ok()?;
    if v.iter().any(|x| x == n) {
        return None;
    }
    v.push(n.to_owned());
    Some(Turn(n.to_owned()))
}
/// ¿Está el correo tal como se abre, sin nada escrito?
pub(super) fn untouched(me: &Me, o: &Out) -> bool {
    let signed = me.sender(o.account).map(|a| signature(&me.login, a));
    let signed = clean::html_text(&signed.unwrap_or_default());
    let text = o.text.trim();
    o.to.is_empty()
        && o.cc.is_empty()
        && o.bcc.is_empty()
        && o.typed.is_empty()
        && o.subject.is_empty()
        && o.atts.is_empty()
        && (text.is_empty() || text == signed.trim())
}
/// Un archivo que llega con el formulario.
pub(super) struct Upload {
    pub(super) name: String,
    /// Lo que pesa, aunque no quepa.
    pub(super) size: u64,
    /// Nada si no cabía.
    pub(super) data: Option<Vec<u8>>,
}
/// Guarda el borrador con lo que llega del formulario. No envía nada. Lo escrito se guarda antes de
/// traer ningún adjunto; con el borrador devuelve qué se ha quedado fuera y por qué.
pub(super) async fn store_draft(
    db: &Database,
    me: &Me,
    f: &Fields,
    files: Vec<Upload>,
) -> Result<(Out, Vec<Fault>), Fault> {
    let mut o = open(db, me, f)?;
    let kind = Kind::of(&o);
    if !may(kind) {
        return Err(Fault::general(
            Refusal::Forbidden,
            "Tu perfil no permite escribir este correo",
        ));
    }
    let a = sender(me, f, &o)?;
    o.account = a.id;
    o.alias = f.alias.clone();
    fill(&mut o, f)?;
    // Lo que no se ha escrito en el redactor llega sin cuenta y sin firma.
    if f.b == 0 && f.c == 0 {
        o.html = clean::signed(&o.html, &signature(&me.login, &a));
        o.text = clean::html_text(&o.html)
    }
    carried::noted(db, &mut o, &f.visto);
    o.updated = now();
    let save = |o| {
        store()
            .save_out(o)
            .map_err(|e| Fault::general(Refusal::Broken, &e))
    };
    let mut o = save(o)?;
    let mut left: Vec<String> = vec![];
    let mut got: Vec<Att> = vec![];
    // Los del mensaje que se reenvía o se corrige, al crear el borrador.
    let mut room = limit().saturating_sub(weight(&o.atts));
    let again = past(me, o.again);
    for i in f.fw.iter().take(20).filter(|_| f.b == 0) {
        let one = match &again {
            Some(p) => p.file(db, me, *i).await,
            None if kind == Kind::Forward => original(db, me, o.origin, *i).await,
            None => break,
        };
        match one {
            Ok(a) if a.size as u64 > room => left.push(too_big(&a.name, a.size as u64)),
            Ok(a) => {
                room -= a.size as u64;
                got.push(a)
            }
            Err(e) => left.push(e),
        }
    }
    // Mientras llegaban se ha podido guardar otra vez: se lee de nuevo, y ya no se espera a nada.
    let picked = f.op == ComposeOp::Document && !f.documento.is_empty();
    if !got.is_empty() || !files.is_empty() || picked {
        o = mine(me, o.id)
            .filter(|o| o.state.editable())
            .ok_or_else(|| Fault::general(Refusal::Busy, UNDER_WAY))?;
        o.atts.extend(got);
        let mut add = |x: Result<(String, Vec<u8>), String>| {
            if let Err(e) = x.and_then(|(name, data)| add_att(&mut o, &name, &data)) {
                left.push(e)
            }
        };
        if picked {
            let doc = doc_bytes(db, &f.documento);
            add(doc.ok_or_else(|| "No se ha podido adjuntar ese documento".into()))
        }
        for x in files {
            let big = too_big(&x.name, x.size);
            add(x.data.map(|d| (x.name, d)).ok_or(big))
        }
        o = save(o)?;
    }
    let left = left.iter().map(|e| Fault::rejected(Field::Files, e));
    Ok((o, left.collect()))
}
const UNDER_WAY: &str = "Este correo ya no es un borrador";
/// El borrador del formulario: el que ya estaba guardado o uno nuevo.
fn open(db: &Database, me: &Me, f: &Fields) -> Result<Out, Fault> {
    if f.b != 0 {
        let gone = || Fault::general(Refusal::Missing, "Este borrador ya no existe");
        let o = mine(me, f.b).ok_or_else(gone)?;
        if !o.state.editable() {
            return Err(Fault::general(Refusal::Busy, UNDER_WAY));
        }
        return Ok(o);
    }
    let mut o = Out {
        author: me.login.clone(),
        state: OutState::Draft,
        created: now(),
        token: f.n.clone(),
        ..Default::default()
    };
    let gone = |text: &str| Fault::general(Refusal::Missing, text);
    // El origen se valida al crear y ya no cambia.
    if f.corrige != 0 {
        let p = past(me, f.corrige).ok_or_else(|| gone("Ya no puedes abrir el correo original"))?;
        o.again = p.m.id;
        o.contact = p.m.contact.filter(|id| me.people.contains_key(id));
    } else if f.origen != 0 {
        let m = me
            .msg(f.origen)
            .filter(|m| me.may(Do::Read, m))
            .ok_or_else(|| gone("Ya no puedes abrir el mensaje al que respondes"))?;
        o.origin = m.id;
        o.kind = match f.tipo {
            Some(kind @ (Answer::All | Answer::Forward)) => kind,
            _ => Answer::Reply,
        };
        o.contact = m.contact;
    } else if let Some(index) = f.presupuesto {
        carried::bind(db, &mut o, f.ct, index, &f.visto)
            .map_err(|why| Fault::general(why, "Ya no puedes enviar ese presupuesto"))?;
    } else if f.ct != 0 {
        o.contact = contacts::find(db, f.ct).ok().map(|c| c.id);
    }
    if f.propuesta != 0
        && let Ok(c) = contacts::find(db, f.ct)
    {
        o.contact = Some(c.id);
        o.proposal = f.propuesta
    }
    Ok(o)
}
/// Cuenta desde la que sale, si la persona puede escribir desde ella y con ese alias.
fn sender(me: &Me, f: &Fields, o: &Out) -> Result<Account, Fault> {
    let no = |text: &str| Fault::rejected(Field::From, text);
    let a = match f.c {
        0 if f.b == 0 => usual(me, 0, |_| true),
        id => me.sender(id),
    };
    let a = a
        .ok_or_else(|| no("Elige una cuenta desde la que puedas escribir"))?
        .clone();
    // Una respuesta sale de la cuenta que recibió el mensaje.
    if o.origin != 0 {
        if let Some(m) = me.msg(o.origin) {
            if m.account != a.id {
                return Err(no(
                    "Una respuesta o un reenvío sale desde el buzón que recibió el mensaje",
                ));
            }
        }
    }
    if !f.alias.is_empty() && !a.aliases.contains(&f.alias) {
        return Err(no("Esa dirección no está autorizada como remitente"));
    }
    Ok(a)
}
/// Reparte lo escrito en Para, CC y CCO. Si algo no es una dirección, se guarda también como está.
fn address_all(o: &mut Out, written: &[&str]) {
    o.typed.clear();
    let mut typed = vec![String::new(); 3];
    for (i, text) in written.iter().enumerate() {
        let (ok, bad) = address::read(text);
        if !bad.is_empty() {
            typed[i] = text.trim().chars().take(4000).collect();
        }
        *[&mut o.to, &mut o.cc, &mut o.bcc][i] = ok;
    }
    if typed.iter().any(|t| !t.is_empty()) {
        o.typed = typed
    }
}
/// Lo escrito en los tres campos de destinatarios, con la corrección que se haya aceptado.
pub(super) fn recipients(f: &Fields) -> [String; 3] {
    let mut all = [&f.para, &f.cc, &f.cco].map(String::clone);
    let mut parts = f.cambiar.splitn(3, '|');
    let (field, bad, good) = (parts.next(), parts.next(), parts.next());
    if let (Some(k), Some(bad), Some(good)) = (field, bad, good)
        && let Some(i) = ["para", "cc", "cco"].iter().position(|x| *x == k)
    {
        all[i] = address::swap(&all[i], bad, good)
    }
    all
}
/// El mensaje saneado. Si llega como texto se respetan sus saltos de línea y lo que tenga entre
/// ángulos: «escribe a <ana@x.es>» no es una etiqueta.
fn body(f: &Fields) -> String {
    clean::compose_html(&if f.html.contains('<') && !f.texto {
        f.html.clone()
    } else {
        clean::typed_html(&f.html)
    })
}
/// Hasta aquí se guarda un mensaje.
pub(super) const LONGEST: usize = 600_000;
/// Destinatarios, asunto y contenido.
fn fill(o: &mut Out, f: &Fields) -> Result<(), Fault> {
    // Un salto de línea no se puede escribir en esos campos: es un intento de añadir cabeceras.
    // Se rechaza en vez de limpiarlo en silencio.
    let lines = |s: &str| s.trim().contains(['\r', '\n']);
    let [to, cc, bcc] = recipients(f);
    for (field, text) in [(Field::To, &to), (Field::Cc, &cc), (Field::Bcc, &bcc)] {
        if lines(text) && !address::read(text).1.is_empty() {
            return Err(Fault::rejected(
                field,
                "Una dirección no puede tener saltos de línea",
            ));
        }
    }
    if lines(&f.asunto) {
        return Err(Fault::rejected(
            Field::Subject,
            "El asunto no puede tener saltos de línea",
        ));
    }
    if f.html.len() > LONGEST {
        return Err(Fault::rejected(
            Field::Text,
            "El mensaje es demasiado largo. Quita texto o envíalo como adjunto",
        ));
    }
    address_all(o, &[&to, &cc, &bcc]);
    o.subject = subject(&f.asunto);
    o.html = body(f);
    o.text = clean::html_text(&o.html);
    if let Some(i) = f.quitar {
        if i < o.atts.len() {
            o.atts.remove(i);
        }
    }
    Ok(())
}
pub(super) fn subject(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(SUBJECT)
        .collect()
}
/// Lo que pueden pesar juntos los adjuntos de un envío.
pub(super) fn limit() -> u64 {
    settings().max_send_mb as u64 * 1_048_576
}
/// Lo que pesan los adjuntos.
fn weight(list: &[Att]) -> u64 {
    list.iter().map(|a| a.size as u64).sum()
}
fn too_big(name: &str, bytes: u64) -> String {
    format!(
        "«{}» ({}) no cabe: los adjuntos de un envío no pueden pasar de {} MB en total",
        files::safe_name(name),
        size(bytes),
        settings().max_send_mb
    )
}
pub(super) fn add_att(o: &mut Out, name: &str, data: &[u8]) -> Result<(), String> {
    let shown = files::safe_name(name);
    if data.is_empty() {
        return Err(format!("«{shown}» está vacío"));
    }
    if o.atts.len() >= 20 {
        return Err(format!(
            "«{shown}» no se ha añadido: el máximo son 20 adjuntos por correo"
        ));
    }
    if weight(&o.atts) + data.len() as u64 > limit() {
        return Err(too_big(name, data.len() as u64));
    }
    let kind = files::inspect(name, data);
    if !kind.risk.is_empty() {
        return Err(format!("No se puede adjuntar «{shown}»: {}", kind.risk));
    }
    let sha = files::keep(data)?;
    o.atts.push(Att {
        name: shown,
        mime: kind.mime.to_owned(),
        size: data.len() as u32,
        sha,
        ..Default::default()
    });
    Ok(())
}
/// ¿Admite adjuntos la cuenta de este borrador?
pub(super) fn takes_files(me: &Me, o: &Out) -> Result<(), Fault> {
    let a = me.sender(o.account);
    if a.is_some_and(|a| a.caps.send_attachments) {
        return Ok(());
    }
    Err(Fault::rejected(
        Field::Files,
        "Esta cuenta no admite adjuntos en los envíos desde el CRM",
    ))
}
/// Añade al borrador un archivo que acaba de llegar y lo guarda.
///
/// Mientras llegaba el archivo se ha podido seguir escribiendo, o enviar el correo: se lee otra
/// vez, y desde aquí hasta guardarlo no se espera a nada. Por eso esta función no es `async`.
pub(super) fn add_file(me: &Me, id: u64, x: &Upload) -> Result<Out, Fault> {
    let Some(mut o) = mine(me, id).filter(|o| o.state.editable()) else {
        return Err(Fault::general(
            Refusal::Busy,
            "Este correo ya no es un borrador: el archivo no se ha añadido",
        ));
    };
    let done = match &x.data {
        Some(data) => add_att(&mut o, &x.name, data),
        None => Err(too_big(&x.name, x.size)),
    };
    done.map_err(|e| Fault::rejected(Field::Files, &e))?;
    o.updated = now();
    store()
        .save_out(o)
        .map_err(|e| Fault::general(Refusal::Broken, &e))
}
fn doc_bytes(db: &Database, spec: &str) -> Option<(String, Vec<u8>)> {
    let mut p = spec.splitn(3, ':');
    match (p.next()?, p.next()?, p.next()) {
        ("p", id, Some(i)) => {
            let c = contacts::find_on(db, id.parse().ok()?, M::Presupuestos, A::Descargar).ok()?;
            let q = c.quotes.get(i.parse::<usize>().ok()?)?;
            Some((
                format!("Presupuesto-{}.pdf", q.number),
                pdf::document(&c, q, false).ok()?,
            ))
        }
        ("c", id, Some(i)) => {
            let c = contacts::find_on(db, id.parse().ok()?, M::Contratos, A::Descargar).ok()?;
            let q = c.quotes.get(i.parse::<usize>().ok()?)?;
            q.contract.as_ref()?;
            Some((
                format!("Contrato-{}.pdf", q.number),
                pdf::document(&c, q, true).ok()?,
            ))
        }
        ("f", key, None) => Some((
            format!("Factura-{key}.pdf"),
            archive::original(db, key, Paper::Invoice)?,
        )),
        ("a", key, Some(id)) => kanban::file_bytes(db, key, id),
        _ => None,
    }
}
/// El correo tal como estaba en el formulario, cuando no se ha podido guardar: para volver a enseñarlo.
/// Si su borrador ya no está, sigue como uno nuevo.
pub(super) fn sketch(db: &Database, me: &Me, f: &Fields) -> Out {
    let kept = mine(me, f.b).filter(|o| o.state.editable());
    let mut o = kept.unwrap_or_else(|| {
        let seen = me.msg(f.origen).is_some_and(|m| me.may(Do::Read, &m));
        let mut o = Out {
            author: me.login.clone(),
            state: OutState::Draft,
            token: if f.b == 0 { f.n.clone() } else { String::new() },
            origin: if seen { f.origen } else { 0 },
            kind: match f.tipo {
                Some(k) if seen => k,
                _ => Answer::New,
            },
            contact: Some(f.ct).filter(|id| me.people.contains_key(id)),
            again: past(me, f.corrige).map_or(0, |p| p.m.id),
            proposal: f.propuesta,
            ..Default::default()
        };
        if let Some(i) = f.presupuesto {
            let _ = carried::bind(db, &mut o, f.ct, i, &f.visto);
        }
        o
    });
    if me.sender(f.c).is_some() {
        o.account = f.c;
        o.alias = f.alias.clone();
    }
    let [to, cc, bcc] = recipients(f);
    address_all(&mut o, &[&to, &cc, &bcc]);
    o.subject = subject(&f.asunto);
    o.html = if f.html.len() > LONGEST {
        f.html.clone()
    } else {
        body(f)
    };
    o
}
