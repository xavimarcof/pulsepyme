//! Lo que se envía en cada paso del asistente, y a qué paso se va después.
use super::*;

type Answer = Result<Response, StatusCode>;

/// Un paso enviado: con qué sesión, sobre qué alta provisional y con qué datos.
struct Step<'a> {
    db: &'a Db,
    headers: &'a HeaderMap,
    session: String,
    draft: String,
    f: org::Fields,
}
pub async fn save(
    State(db): State<Db>,
    headers: HeaderMap,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Answer {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let f = org::Fields(pairs);
    let session = session(&headers).ok_or(StatusCode::FORBIDDEN)?;
    let draft = f.get("a").to_owned();
    if !draft.is_empty()
        && !(draft.len() <= 64
            && draft
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let step = Step {
        db: &db,
        headers: &headers,
        session,
        draft,
        f,
    };
    match WizardOp::parse(step.f.get("op")) {
        WizardOp::Address => Ok(step.address().await),
        WizardOp::OAuth => step.oauth().await,
        WizardOp::Access => Ok(step.access().await),
        WizardOp::Test => Ok(step.test().await),
        WizardOp::TestMessage => Ok(step.test_message().await),
        WizardOp::Choose => step.choose().await,
        WizardOp::Connect => step.connect().await,
        WizardOp::Unknown => Err(StatusCode::BAD_REQUEST),
    }
}
impl Step<'_> {
    /// Reconoce el proveedor por la dirección y lleva a la forma de acceso que le toca.
    async fn address(&self) -> Response {
        let email = self.f.get("email").to_ascii_lowercase();
        let p = self.f.get("p");
        if !address_ok(&email) {
            return address(p, &email, "Escribe una dirección de correo completa").into_response();
        }
        if let Some(why) = taken(&email) {
            return address(p, &email, &why).into_response();
        }
        let (p, by) = recognize(p, &email).await;
        let via = GoogleWay::parse(self.f.get("via"));
        access_step(p, &email, by, via).await.into_response()
    }
    async fn oauth(&self) -> Answer {
        let email = self.f.get("email").to_ascii_lowercase();
        let Some(p) = catalog::mail(self.f.get("p")).filter(|p| p.uses("oauth")) else {
            return Err(StatusCode::BAD_REQUEST);
        };
        Ok(match oauth_start(&self.session, &email).await {
            Ok(url) => integraciones::leave(&p.nombre, &p.logo, &url),
            Err(NoExit::Untrusted) => problem(
                "No se puede continuar",
                "La dirección para autorizar la cuenta no es de Microsoft. No se ha abierto.",
            ),
            Err(NoExit::Because(why)) => microsoft(p, &email, &why).await.into_response(),
        })
    }
    /// Servidores y contraseña. Si algo no vale, se vuelve a enseñar lo escrito.
    async fn access(&self) -> Response {
        let mut x = Access::read(&self.f);
        match open_draft(&self.session, &self.f, &mut x).await {
            Ok(draft) => go(4, &draft, ""),
            Err(why) => password_form(&x, &why).into_response(),
        }
    }
    async fn test(&self) -> Response {
        let req = json!({"op": "test", "session": self.session, "draft": self.draft});
        match provider::setup(req, 60).await {
            Ok(_) => go(4, &self.draft, ""),
            Err(e) if e.code == "limit" => go(
                4,
                &self.draft,
                "Has probado muchas veces seguidas. Espera unos minutos: el proveedor podría bloquear la cuenta.",
            ),
            Err(e) if e.code == "draft" => problem("No se puede continuar", e.text()),
            Err(e) => go(4, &self.draft, e.text()),
        }
    }
    /// Un único correo real, con texto fijo, a quien se haya escrito y confirmado.
    async fn test_message(&self) -> Response {
        let to = self.f.get("para").to_ascii_lowercase();
        if self.f.get("confirmar") != "si" || !address_ok(&to) {
            return go(
                4,
                &self.draft,
                "Escribe el destinatario y confirma el envío",
            );
        }
        let v = match draft_of(self.headers, &self.draft).await {
            Ok(v) => v,
            Err(r) => return r,
        };
        let r = send_test(self.db, &self.session, &self.draft, &v, &to).await;
        let text = match r {
            Ok(_) => format!("✓Mensaje de prueba enviado a {to}"),
            Err(e) => format!("La prueba no se ha enviado. {}", e.text()),
        };
        go(4, &self.draft, &text)
    }
    async fn choose(&self) -> Answer {
        let (f, draft) = (&self.f, &self.draft);
        let v = match draft_of(self.headers, draft).await {
            Ok(v) => v,
            Err(r) => return Ok(r),
        };
        let email = v["address"].as_str().unwrap_or_default();
        let known = known_folders(&v["folders"]);
        match Choice::read(f, email, &known) {
            Ok(c) => {
                save_choice(draft, &c).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
                Ok(go(6, draft, ""))
            }
            // Se vuelve a enseñar todo lo que se había elegido, y lo que falta, en su sitio.
            Err((gap, text)) => {
                let shared = f.get("tipo") == "compartido";
                let missing = Missing { gap, text, shared };
                let c = Choice::sketch(f, &known);
                Ok(personal_page(draft, &v, &c, "", Some(&missing)).into_response())
            }
        }
    }
    /// Último paso. Si algo falta, se vuelve al paso donde se arregla.
    async fn connect(&self) -> Answer {
        let draft = &self.draft;
        let v = match draft_of(self.headers, draft).await {
            Ok(v) => v,
            Err(r) => return Ok(r),
        };
        let a = match commit(self.db, &self.session, draft, &v).await {
            Ok(a) => a,
            Err(Halt::Wiping(why)) => return Ok(go(6, draft, &why)),
            Err(Halt::Unchosen) => {
                return Ok(go(5, draft, "Antes de conectar, completa este paso"));
            }
            Err(Halt::Untested) => {
                return Ok(go(
                    4,
                    draft,
                    "Vuelve a probar la conexión antes de terminar",
                ));
            }
            Err(Halt::Refused(why)) => return Ok(go(6, draft, why)),
            Err(Halt::Storage) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
        };
        Ok(Redirect::to(&format!(
            "/crm/ajustes/correo?aviso={}#cuenta-{}",
            if editing(&v) {
                "Conexi%C3%B3n%20actualizada"
            } else {
                "Buz%C3%B3n%20conectado"
            },
            a.id
        ))
        .into_response())
    }
}
