//! Preferencias de la bandeja: cómo se ve en este dispositivo y las de la persona.
use super::*;

#[derive(Clone, Copy)]
pub struct Prefs {
    /// Filas cómodas (dos líneas de extracto) en lugar de compactas.
    pub roomy: bool,
    /// Panel de lectura junto a la lista.
    pub pane: bool,
    /// Agrupar por conversaciones.
    pub threads: bool,
    /// Bandeja a pantalla completa (sin el menú del CRM).
    pub wide: bool,
    /// Carpetas plegadas.
    pub slim: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            roomy: false,
            pane: true,
            threads: true,
            wide: false,
            slim: false,
        }
    }
}
impl Prefs {
    pub fn read(headers: &HeaderMap) -> Prefs {
        let mut p = Prefs::default();
        for part in headers
            .get_all("cookie")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
        {
            if let Some(v) = part.trim().strip_prefix("pul_correo=") {
                p.roomy = v.contains('a');
                p.pane = !v.contains('l');
                p.threads = !v.contains('m');
                p.wide = v.contains('w');
                p.slim = v.contains('s');
            }
        }
        p
    }
    pub fn cookie(&self) -> String {
        let mut v = String::from("c");
        for (on, c) in [
            (self.roomy, 'a'),
            (!self.pane, 'l'),
            (!self.threads, 'm'),
            (self.wide, 'w'),
            (self.slim, 's'),
        ] {
            if on {
                v.push(c)
            }
        }
        web::cookie("pul_correo", &v, "Strict", 31_536_000)
    }
}
/// Preferencias: las de la vista (cookie del dispositivo) y las de la persona.
pub async fn prefs(
    State(db): State<Db>,
    headers: HeaderMap,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    let f = org::Fields(pairs);
    if f.has("op") {
        let me = me(&db);
        if me.login.is_empty() || team::preview() {
            return StatusCode::FORBIDDEN.into_response();
        }
        return match setup::mine_save(&db, &me, &f) {
            Ok(text) => Redirect::to(&format!("/crm/buzon/preferencias?aviso={}", enc(text)))
                .into_response(),
            Err(code) => code.into_response(),
        };
    }
    let mut p = Prefs::read(&headers);
    let on = |k: &str| f.has(k).then(|| f.get(k) == "1");
    if let Some(v) = on("comoda") {
        p.roomy = v
    }
    if let Some(v) = on("panel") {
        p.pane = v
    }
    if let Some(v) = on("hilos") {
        p.threads = v
    }
    if let Some(v) = on("ancho") {
        p.wide = v
    }
    if let Some(v) = on("carpetas") {
        p.slim = v
    }
    let mut r = Redirect::to(&back(f.get("volver"))).into_response();
    if let Ok(v) = HeaderValue::from_str(&p.cookie()) {
        r.headers_mut().append("set-cookie", v);
    }
    r
}
