//! Los proveedores de IA: cómo se le habla a cada uno, la petición y la comprobación de una clave.
//! La petición la hace un proceso aparte (`pulsepyme provider-worker`), que tiene red pero no la base:
//! solo recibe el texto ya preparado y la clave.
use super::*;
use ia::{Fault, KeyState, Used, fallos};
use std::io::{Read, Write};
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};
mod place;
use place::agent;
pub(crate) use place::{Home, url_ok};

states! {
    /// Quién responde a un agente y en qué formato hay que hablarle.
    pub(crate) enum Kind {
        OpenAi = "openai",
        Responses = "responses",
        Anthropic = "anthropic",
        Gemini = "gemini",
        /// Cualquier dirección que hable como OpenAI.
        Compatible = "compatible",
        /// API JSON con su propia plantilla.
        Custom = "custom",
        /// Un proveedor de Ajustes: `url` dice cuál, y la clave no está en el agente.
        Central = "central",
    }
}
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Api {
    pub kind: Kind,
    pub url: String,
    pub model: String,
    pub secret: String,
    pub template: String,
    pub pointer: String,
    pub header: String,
    /// La dirección de un servidor propio, tal como la ha escrito quien administra. Solo la pone `ia`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub home: String,
    /// Lo que este proveedor pide además en cada petición.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub extra: Value,
}
impl Api {
    pub fn endpoint(&self) -> String {
        match self.kind {
            Kind::OpenAi => "https://api.openai.com/v1/chat/completions".into(),
            Kind::Responses => "https://api.openai.com/v1/responses".into(),
            Kind::Anthropic => "https://api.anthropic.com/v1/messages".into(),
            Kind::Gemini => format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                self.model
            ),
            Kind::Compatible | Kind::Custom | Kind::Central | Kind::Other(_) => self.url.clone(),
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        match self.kind {
            Kind::OpenAi
            | Kind::Responses
            | Kind::Anthropic
            | Kind::Gemini
            | Kind::Compatible
            | Kind::Custom => {}
            Kind::Central | Kind::Other(_) => return Err("Proveedor no admitido"),
        }
        if self.model.is_empty()
            || self.model.len() > 160
            || !self
                .model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-:/@".contains(&b))
            || self.model.contains("..")
            || (self.kind == Kind::Gemini && self.model.contains('/'))
        {
            return Err("Revisa el identificador de modelo");
        }
        let own = !self.home.is_empty();
        // Un servidor propio puede no pedir clave.
        if !(own && self.secret.is_empty())
            && (!(8..=4096).contains(&self.secret.len())
                || !self.secret.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err("Introduce una clave de API válida");
        }
        let endpoint = self.endpoint();
        if own {
            if self.kind != Kind::Compatible
                || Home::read(&self.home).is_none()
                || endpoint != format!("{}/chat/completions", self.home)
            {
                return Err("La dirección de tu servidor no es válida");
            }
        } else {
            place::public(&endpoint)?
        }
        if [
            &endpoint,
            &self.template,
            &self.model,
            &self.pointer,
            &self.url,
            &self.header,
        ]
        .iter()
        .any(|v| self.leaks(v))
        {
            return Err("Usa solo el campo de clave para la credencial");
        }
        if self.kind == Kind::Custom {
            let body: Value =
                serde_json::from_str(&self.template).map_err(|_| "Plantilla JSON inválida")?;
            if self.template.len() > 6000
                || !body.is_object()
                || !body.to_string().contains("\"$prompt\"")
                || !self.pointer.starts_with('/')
                || self.pointer.len() > 200
            {
                return Err("Revisa la plantilla y la ruta JSON de la respuesta");
            }
            let h = self.header.to_ascii_lowercase();
            if h != "bearer"
                && !(h.starts_with("x-")
                    && h.len() < 80
                    && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                && h != "api-key"
            {
                return Err("Cabecera no admitida. Usa bearer, api-key o X-…");
            }
        }
        Ok(())
    }
    /// ¿Lleva dentro la clave?
    pub(super) fn leaks(&self, text: &str) -> bool {
        !self.secret.is_empty() && text.contains(&self.secret)
    }
    fn body(&self, prompt: &str) -> Option<Value> {
        let messages = json!([{"role":"user","content":prompt}]);
        Some(match self.kind {
            Kind::Responses => json!({"model":self.model,"input":prompt,"store":false}),
            Kind::Anthropic => json!({"model":self.model,"messages":messages,"max_tokens":8000}),
            Kind::Gemini => json!({"contents":[{"parts":[{"text":prompt}]}]}),
            Kind::Custom => {
                fn fill(v: &mut Value, p: &str, m: &str) {
                    match v {
                        Value::Array(a) => a.iter_mut().for_each(|item| fill(item, p, m)),
                        Value::Object(o) => o.values_mut().for_each(|item| fill(item, p, m)),
                        Value::String(s) if s == "$prompt" => *s = p.into(),
                        Value::String(s) if s == "$model" => *s = m.into(),
                        _ => {}
                    }
                }
                let mut body = serde_json::from_str(&self.template).ok()?;
                fill(&mut body, prompt, &self.model);
                body
            }
            Kind::OpenAi | Kind::Compatible | Kind::Central | Kind::Other(_) => {
                let mut body = json!({"model":self.model,"messages":messages});
                if let (Some(body), Some(extra)) = (body.as_object_mut(), self.extra.as_object()) {
                    body.extend(extra.clone())
                }
                body
            }
        })
    }
    fn extract<'a>(&self, data: &'a Value) -> Option<&'a str> {
        match self.kind {
            Kind::Responses => data["output"]
                .as_array()?
                .iter()
                .filter_map(|m| m["content"].as_array())
                .flatten()
                .find(|p| p["type"] == "output_text")?["text"]
                .as_str(),
            Kind::Anthropic => data["content"]
                .as_array()?
                .iter()
                .find(|p| p["type"] == "text")?["text"]
                .as_str(),
            Kind::Gemini => data.pointer("/candidates/0/content/parts/0/text")?.as_str(),
            Kind::Custom => data.pointer(&self.pointer)?.as_str(),
            Kind::OpenAi | Kind::Compatible | Kind::Central | Kind::Other(_) => {
                // Casi todos devuelven el texto tal cual; alguno, una lista de fragmentos.
                let c = data.pointer("/choices/0/message/content")?;
                c.as_str().or_else(|| {
                    c.as_array()?.iter().find(|p| p["type"] == "text")?["text"].as_str()
                })
            }
        }
    }
    fn send(&self, prompt: &str) -> Result<(String, Used), Fault> {
        self.validate().map_err(|_| KeyState::Format)?;
        let agent = agent(85, Home::read(&self.home));
        let req = agent
            .post(self.endpoint())
            .header("Accept", "application/json");
        let req = match self.kind {
            Kind::Anthropic => req
                .header("x-api-key", &self.secret)
                .header("anthropic-version", "2023-06-01"),
            Kind::Gemini => req.header("x-goog-api-key", &self.secret),
            Kind::Custom if !self.header.eq_ignore_ascii_case("bearer") => {
                req.header(self.header.as_str(), &self.secret)
            }
            _ if self.secret.is_empty() => req,
            _ => req.header("Authorization", format!("Bearer {}", self.secret)),
        };
        let res = req
            .send_json(self.body(prompt).ok_or(KeyState::Format)?)
            .map_err(|_| KeyState::Network)?;
        let data = receive(res, 2 * 1024 * 1024)?;
        Ok((self.accept(&data)?, Used::found(&data)))
    }
    /// El texto de una respuesta que ha llegado con un estado de éxito.
    fn accept(&self, data: &Value) -> Result<String, Fault> {
        let text = self.extract(data);
        // Un intermediario puede fallar cuando ya ha contestado que va bien: el error va dentro, y puede
        // traer además un trozo de texto. En una API a medida ese campo puede ser cualquier otra cosa.
        let failed = [data, &data["choices"][0]]
            .into_iter()
            .find(|v| fallos::flagged(&v["error"]));
        if let Some(v) = failed.filter(|_| text.is_none() || self.kind != Kind::Custom) {
            return Err(fallos::http(200, "", v, Utc::now().timestamp()));
        }
        text.map(answer)
            .filter(|t| !t.is_empty() && !self.leaks(t) && t.len() <= 32000)
            .map(str::to_owned)
            .ok_or(KeyState::Format.into())
    }
}
/// La respuesta sin lo que el modelo ha pensado antes, que algunos servidores dejan delante.
fn answer(text: &str) -> &str {
    let text = text.trim();
    match text.strip_prefix("<think>") {
        Some(rest) => rest.split_once("</think>").map_or("", |(_, t)| t).trim(),
        None => text,
    }
}
/// El JSON de una respuesta o, si no ha ido bien, por qué. El cuerpo del error se lee para eso y se tira.
fn receive(mut res: ureq::http::Response<ureq::Body>, max: u64) -> Result<Value, Fault> {
    let status = res.status().as_u16();
    if (200..300).contains(&status) {
        let body = res.body_mut().with_config().limit(max).read_json();
        return body.map_err(|_| KeyState::Format.into());
    }
    let header = |name: &str| res.headers().get(name)?.to_str().ok().map(str::to_owned);
    let wait = header("retry-after").or_else(|| header("x-ratelimit-reset"));
    let body = res.body_mut().with_config().limit(65536).read_json();
    Err(fallos::http(
        status,
        &wait.unwrap_or_default(),
        &body.unwrap_or_default(),
        Utc::now().timestamp(),
    ))
}
states! {
    /// Cómo es la respuesta del listado de modelos de un proveedor.
    pub(crate) enum Listing {
        OpenAi = "openai",
        Anthropic = "anthropic",
        Gemini = "gemini",
        OpenRouter = "openrouter",
        Cohere = "cohere",
        /// Alibaba Cloud.
        DashScope = "dashscope",
    }
}
states! {
    /// Cabecera en la que un proveedor espera la clave.
    pub(crate) enum KeyHeader {
        Bearer = "bearer",
        ApiKey = "x-api-key",
        Google = "x-goog-api-key",
    }
}
/// Comprobación de una clave sin generar texto: pide la lista de modelos y, si el proveedor
/// lo ofrece, el saldo o los límites.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Probe {
    pub models_url: String,
    pub format: Listing,
    pub header: KeyHeader,
    pub usage_url: String,
    /// Consulta que exige la clave, cuando el listado de modelos es público.
    pub check_url: String,
    pub secret: String,
    /// La dirección de un servidor propio. Vacía, el proveedor está en internet.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub home: String,
}
impl Probe {
    fn allowed(&self, url: &str) -> bool {
        if self.home.is_empty() {
            return url_ok(url);
        }
        Home::read(&self.home).is_some() && url == format!("{}/models", self.home)
    }
    fn get(&self, url: &str, max: u64) -> Result<Value, Fault> {
        self.page(url, "", max)
    }
    /// `query`: lo que hay que añadir para que el listado venga entero.
    fn page(&self, url: &str, query: &str, max: u64) -> Result<Value, Fault> {
        if !self.allowed(url) || !self.secret.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(KeyState::Format.into());
        }
        let req = agent(25, Home::read(&self.home))
            .get(format!("{url}{query}"))
            .header("Accept", "application/json");
        let req = match self.header {
            KeyHeader::ApiKey => req
                .header("x-api-key", &self.secret)
                .header("anthropic-version", "2023-06-01"),
            KeyHeader::Google => req.header("x-goog-api-key", &self.secret),
            _ if self.secret.is_empty() => req,
            KeyHeader::Bearer | KeyHeader::Other(_) => {
                req.header("Authorization", format!("Bearer {}", self.secret))
            }
        };
        let res = req.call().map_err(|_| KeyState::Network)?;
        // Google contesta 400 a una clave que no existe.
        if res.status().as_u16() == 400 && self.header == KeyHeader::Google {
            return Err(KeyState::Auth.into());
        }
        receive(res, max)
    }
    /// Los modelos que puede usar la clave. Los listados largos vienen por páginas: se pide la mayor que
    /// admiten y, si no basta, las siguientes.
    fn models(&self) -> Result<Vec<String>, Fault> {
        const MAX: u64 = 8 * 1024 * 1024;
        let query = match self.format {
            Listing::Gemini => "?pageSize=1000",
            Listing::Anthropic => "?limit=1000",
            Listing::Cohere => "?endpoint=chat&page_size=1000",
            Listing::DashScope => {
                let mut out = vec![];
                for n in 1..=5 {
                    let query = format!("?page_no={n}&page_size=100");
                    let v = self.page(&self.models_url, &query, MAX)?;
                    out.extend(names(&v));
                    if v["output"]["total"].as_u64().unwrap_or(0) <= n * 100 {
                        break;
                    }
                }
                return Ok(tidy(out));
            }
            Listing::OpenAi | Listing::OpenRouter | Listing::Other(_) => "",
        };
        Ok(names(&self.page(&self.models_url, query, MAX)?))
    }
    fn run(&self) -> Result<Value, Fault> {
        // Si el listado es público no demuestra nada: primero, algo que pida la clave.
        if !self.check_url.is_empty() && self.check_url != self.models_url {
            self.get(&self.check_url, 65536)?;
        }
        let models = self.models()?;
        // El saldo es un extra: si falla, la clave sigue siendo válida.
        let usage = if self.usage_url.is_empty() {
            Value::Null
        } else {
            self.get(&self.usage_url, 65536).unwrap_or(Value::Null)
        };
        let out = json!({"models": models, "usage": usage});
        if !self.secret.is_empty() && out.to_string().contains(&self.secret) {
            return Err(KeyState::Format.into());
        }
        Ok(out)
    }
}
/// Identificadores de modelo en las respuestas de listado conocidas.
fn names(v: &Value) -> Vec<String> {
    let list = v["data"]
        .as_array()
        .or(v["models"].as_array())
        .or(v["output"]["models"].as_array())
        // Together contesta con la lista a secas.
        .or(v.as_array());
    // Algunos mezclan modelos que no escriben texto: cada uno lo dice a su manera.
    let writes = |m: &&Value| {
        let lists = |field: &Value, word: &str| {
            field.as_array().is_none_or(|a| a.iter().any(|x| x == word))
        };
        lists(&m["supportedGenerationMethods"], "generateContent")
            && lists(&m["endpoints"], "chat")
            && lists(&m["inference_metadata"]["response_modality"], "Text")
            && m["is_deprecated"] != true
            && m["type"]
                .as_str()
                .is_none_or(|t| matches!(t, "chat" | "language" | "model" | "llm" | "vlm"))
    };
    let found = list.map_or(&[][..], Vec::as_slice).iter().filter(writes);
    tidy(
        found
            .filter_map(|m| {
                m["id"]
                    .as_str()
                    .or(m["model"].as_str())
                    .or(m["name"].as_str())
            })
            .map(|s| s.trim_start_matches("models/").to_owned())
            .collect(),
    )
}
/// Sin los que no se podrían pedir, en orden y sin repetir.
fn tidy(mut list: Vec<String>) -> Vec<String> {
    list.retain(|s| {
        !s.is_empty()
            && s.len() <= 160
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-:/@".contains(&b))
    });
    list.sort();
    list.dedup();
    list.truncate(600);
    list
}
/// Solo contesta al CRM, que se ejecuta con su mismo usuario: lo dice el sistema por el otro extremo de la
/// conexión, no quien llama.
fn verify_peer() -> Result<(), &'static str> {
    let peer = rustix::net::sockopt::socket_peercred(std::io::stdin()).map_err(|_| "denied")?;
    if peer.uid == rustix::process::geteuid() {
        Ok(())
    } else {
        Err("denied")
    }
}
pub fn worker() -> Result<(), Box<dyn std::error::Error>> {
    verify_peer()?;
    let ask: Value =
        serde_json::from_reader(std::io::stdin().take(262144)).map_err(|_| "invalid")?;
    // Una pareja [proveedor, texto] genera; un objeto con `probe` comprueba la clave.
    let result = if ask["probe"].is_object() {
        let p: Probe = serde_json::from_value(ask["probe"].clone()).map_err(|_| "invalid")?;
        p.run().unwrap_or_else(Fault::reply)
    } else {
        let (api, prompt): (Api, String) = serde_json::from_value(ask).map_err(|_| "invalid")?;
        match api.send(&prompt) {
            Ok((text, used)) => json!({"text":text,"used":used}),
            Err(fault) => fault.reply(),
        }
    };
    std::io::stdout().write_all(result.to_string().as_bytes())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom() {
        let mut a = Api {
            kind: Kind::Custom,
            url: "https://ai.example.org/generate".into(),
            model: "test".into(),
            secret: "clave-ficticia".into(),
            template: r#"{"input":"$prompt","model":"$model"}"#.into(),
            pointer: "/answer".into(),
            header: "X-Token".into(),
            ..Default::default()
        };
        assert!(a.validate().is_ok());
        assert_eq!(a.body("a\"b"), Some(json!({"input":"a\"b","model":"test"})));
        assert_eq!(a.extract(&json!({"answer":"ok"})), Some("ok"));
        for url in [
            "http://ai.example.org",
            "https://127.0.0.1",
            "https://user@a.example",
            "https://a.example/?secret=1",
        ] {
            a.url = url.into();
            assert!(a.validate().is_err())
        }
    }
}
#[cfg(test)]
mod response_tests {
    use super::*;
    #[test]
    fn un_exito_puede_traer_el_error_dentro() {
        let api = |kind| Api {
            kind,
            secret: "clave-ficticia".into(),
            pointer: "/answer".into(),
            ..Default::default()
        };
        let compatible = api(Kind::Compatible);
        let di = |v: Value| compatible.accept(&v);
        let texto = json!({"message":{"content":" hola "}});
        assert_eq!(di(json!({"choices":[texto]})), Ok("hola".into()));
        assert_eq!(
            di(json!({"choices":[texto],"error":null})),
            Ok("hola".into())
        );
        let fallo = json!({"code":402,"message":"Insufficient credits"});
        assert_eq!(di(json!({"error":fallo})), Err(KeyState::Credit.into()));
        // Con un trozo de texto delante, tampoco vale.
        assert_eq!(
            di(
                json!({"choices":[{"message":{"content":"ho"},"finish_reason":"error","error":{"code":429,"message":"Rate limited"}}]})
            ),
            Err(KeyState::Limit.into())
        );
        for raro in [
            json!({"choices":[]}),
            json!({"choices":[{"message":{"content":""}}]}),
            json!({"choices":[{"message":{"content":"la clave-ficticia"}}]}),
            json!("hola"),
        ] {
            assert_eq!(di(raro), Err(KeyState::Format.into()));
        }
        // En una API a medida, `error` no tiene por qué ser un fallo si hay respuesta.
        let medida = api(Kind::Custom);
        assert_eq!(
            medida.accept(&json!({"answer":"hola","error":"ninguno"})),
            Ok("hola".into())
        );
        assert_eq!(
            medida.accept(&json!({"error":"no va"})),
            Err(KeyState::Network.into())
        );
    }
    #[test]
    fn listados_de_modelos() {
        for v in [
            json!({"object":"list","data":[{"id":"b-2"},{"id":"a-1"},{"id":"a-1"}]}),
            json!({"models":[{"name":"models/a-1","supportedGenerationMethods":["generateContent"]},{"name":"models/voz","supportedGenerationMethods":["embedContent"]},{"name":"models/b-2","supportedGenerationMethods":["generateContent"]}]}),
        ] {
            assert_eq!(names(&v), ["a-1", "b-2"]);
        }
        for v in [
            json!({"models":[{"name":"a-1","endpoints":["chat"]},{"name":"b-2","endpoints":["chat","embed"]},{"name":"vec","endpoints":["embed"]},{"name":"viejo","endpoints":["chat"],"is_deprecated":true}]}),
            json!({"output":{"total":3,"models":[{"model":"a-1","name":"A 1","inference_metadata":{"response_modality":["Text"]}},{"model":"b-2","name":"B 2"},{"model":"foto","inference_metadata":{"response_modality":["Image"]}}]}}),
            json!([{"id":"b-2","type":"chat"},{"id":"a-1","type":"chat"},{"id":"foto","type":"image"}]),
        ] {
            assert_eq!(names(&v), ["a-1", "b-2"]);
        }
        assert!(names(&json!({"data":[{"id":"<script>"},{"id":""}]})).is_empty());
        assert!(names(&json!({"error":"x"})).is_empty());
    }
    #[test]
    fn un_servidor_propio_va_a_su_direccion() {
        let own = Api {
            kind: Kind::Compatible,
            url: "http://localhost:11434/v1/chat/completions".into(),
            home: "http://localhost:11434/v1".into(),
            model: "modelo:7b".into(),
            ..Default::default()
        };
        assert!(own.validate().is_ok());
        let but = |f: fn(&mut Api)| {
            let mut api = own.clone();
            f(&mut api);
            api.validate()
        };
        // Sin decir que es propio, una dirección de la red no vale.
        assert!(but(|a| a.home.clear()).is_err());
        assert!(but(|a| a.url = "http://localhost:22/v1/chat/completions".into()).is_err());
        assert!(but(|a| a.url = "http://localhost:11434/api/delete".into()).is_err());
        assert!(but(|a| a.home = "http://169.254.169.254/v1".into()).is_err());
        assert!(but(|a| a.kind = Kind::Custom).is_err());
        assert!(but(|a| a.secret = "corta".into()).is_err());
        assert!(
            own.accept(&json!({"choices":[{"message":{"content":"hola"}}]}))
                .is_ok()
        );
        let probe = Probe {
            home: own.home.clone(),
            ..Default::default()
        };
        assert!(probe.allowed("http://localhost:11434/v1/models"));
        for url in [
            "http://localhost:11434/v1/otra",
            "http://localhost:22/v1/models",
            "https://api.example.org/v1/models",
        ] {
            assert!(!probe.allowed(url), "{url}");
        }
        assert!(!Probe::default().allowed("http://localhost:11434/v1/models"));
    }
    #[test]
    fn lo_pensado_no_es_la_respuesta() {
        assert_eq!(answer(" <think>a ver</think>\n\nhola "), "hola");
        assert_eq!(answer("<think>se ha cortado"), "");
        assert_eq!(answer("hola <think>"), "hola <think>");
    }
    #[test]
    fn formats() {
        for (kind, data) in [
            (
                Kind::OpenAi,
                json!({"choices":[{"message":{"content":"hola"}}]}),
            ),
            (
                Kind::Responses,
                json!({"output":[{"type":"reasoning"},{"content":[{"type":"output_text","text":"hola"}]}]}),
            ),
            (
                Kind::Gemini,
                json!({"candidates":[{"content":{"parts":[{"text":"hola"}]}}]}),
            ),
            (
                Kind::Anthropic,
                json!({"content":[{"type":"text","text":"hola"}]}),
            ),
        ] {
            let api = Api {
                kind,
                model: "test".into(),
                secret: "clave-ficticia".into(),
                ..Default::default()
            };
            assert!(api.validate().is_ok());
            let body = api.body("mensaje").expect("solicitud").to_string();
            assert!(body.contains("mensaje") && !body.contains(&api.secret));
            assert_eq!(api.extract(&data), Some("hola"));
            if kind == Kind::OpenAi {
                let parts = json!({"choices":[{"message":{"content":[{"type":"thinking"},{"type":"text","text":"hola"}]}}]});
                assert_eq!(api.extract(&parts), Some("hola"));
            }
            assert!(api.extract(&json!({"error":"otra cosa"})).is_none());
        }
    }
}
