//! Lo que pide la dirección de la bandeja: vista, buzón, búsqueda y filtros.
use super::*;

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Ask {
    /// Vista o carpeta.
    pub v: String,
    /// Cuenta; 0 = todos los buzones.
    pub c: u64,
    pub q: String,
    /// Filtros rápidos, separados por comas.
    pub f: String,
    pub cat: String,
    pub et: String,
    pub asg: String,
    pub desde: String,
    pub hasta: String,
    pub ct: u64,
    /// Carpeta propia del buzón (huella de su ruta).
    pub d: u32,
    pub de: String,
    pub para: String,
    pub asunto: String,
    pub p: usize,
    /// Mensaje abierto.
    pub m: u64,
    pub img: u8,
    pub txt: u8,
    pub parcial: u8,
    pub aviso: String,
}
impl Ask {
    pub fn view(&self) -> View {
        View::parse(&self.v).unwrap_or_default()
    }
    /// Categoría por la que se filtra. Una que no existe es como «sin clasificar».
    pub(super) fn category(&self) -> Cat {
        Cat::parse(&self.cat).unwrap_or(Cat::Unset)
    }
    pub(super) fn has(&self, f: &str) -> bool {
        self.f.split(',').any(|x| x == f)
    }
    /// Consulta de la URL sin el mensaje abierto ni la página.
    pub fn base(&self) -> String {
        let mut out = vec![];
        let mut push = |k: &str, v: &str| {
            if !v.is_empty() {
                out.push(format!("{k}={}", enc(v)))
            }
        };
        if self.view() != View::Inbox {
            push("v", self.view().key());
        }
        if self.c != 0 {
            push("c", &self.c.to_string());
        }
        push("q", self.q.trim());
        push("f", &self.f);
        push("cat", &self.cat);
        push("et", &self.et);
        push("asg", &self.asg);
        push("desde", &self.desde);
        push("hasta", &self.hasta);
        push("de", &self.de);
        push("para", &self.para);
        push("asunto", &self.asunto);
        if self.ct != 0 {
            push("ct", &self.ct.to_string());
        }
        if self.d != 0 {
            push("d", &self.d.to_string());
        }
        out.join("&")
    }
    pub fn url(&self, extra: &str) -> String {
        let base = self.base();
        match (base.is_empty(), extra.is_empty()) {
            (true, true) => "/crm/buzon".into(),
            (true, false) => format!("/crm/buzon?{extra}"),
            (false, true) => format!("/crm/buzon?{base}"),
            (false, false) => format!("/crm/buzon?{base}&{extra}"),
        }
    }
    /// La misma consulta cambiando de vista (conserva la cuenta, no la búsqueda).
    pub(super) fn to_view(&self, v: View) -> String {
        Ask {
            v: v.key().into(),
            c: self.c,
            ..Default::default()
        }
        .url("")
    }
    pub(super) fn toggled(&self, f: &str) -> String {
        let mut list: Vec<&str> = self.f.split(',').filter(|x| !x.is_empty()).collect();
        if list.contains(&f) {
            list.retain(|x| *x != f)
        } else {
            // Los dos periodos se excluyen entre sí.
            if f == "7d" || f == "30d" {
                list.retain(|x| *x != "7d" && *x != "30d")
            }
            list.push(f)
        }
        Ask {
            f: list.join(","),
            p: 0,
            m: 0,
            ..self.clone()
        }
        .url("")
    }
    pub fn find(&self, prefs: &Prefs) -> Find {
        let mut q = Find {
            view: self.view(),
            account: self.c,
            dir: self.d,
            threads: prefs.threads,
            from: search::Query::new(&self.de),
            to: search::Query::new(&self.para),
            subject: search::Query::new(&self.asunto),
            unread: self.has("nl"),
            starred: self.has("dest"),
            att: self.has("adj"),
            waiting: self.has("resp"),
            kind: if self.has("cli") {
                1
            } else if self.has("opo") {
                2
            } else {
                0
            },
            cat: (!self.cat.is_empty()).then(|| self.category()),
            label: store::fold(self.et.trim()),
            assigned: self.asg.trim().to_owned(),
            contact: self.ct,
            since: parse_day(&self.desde).unwrap_or(0),
            until: (self.hasta.parse::<NaiveDate>().ok())
                .and_then(|d| d.succ_opt())
                .and_then(|d| parse_day(&d.to_string()))
                .unwrap_or(0),
            ..Default::default()
        };
        if self.has("7d") {
            q.since = q.since.max(now() - 7 * 86400)
        }
        if self.has("30d") {
            q.since = q.since.max(now() - 30 * 86400)
        }
        // Operadores en la caja de búsqueda: de: para: asunto:
        let mut words = vec![];
        for word in self.q.split_whitespace() {
            let low = store::fold(word);
            if let Some(v) = low.strip_prefix("de:") {
                q.from = search::Query::new(v)
            } else if let Some(v) = low.strip_prefix("para:") {
                q.to = search::Query::new(v)
            } else if let Some(v) = low.strip_prefix("asunto:") {
                q.subject = search::Query::new(v)
            } else {
                words.push(low)
            }
        }
        q.words = search::Query::new(&words.join(" "));
        // Una búsqueda mira todo el correo, no solo la carpeta abierta.
        q.everywhere = q.filtered() && matches!(q.view, View::Inbox) && q.dir == 0;
        q
    }
}
