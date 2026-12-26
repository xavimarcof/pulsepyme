//! Los textos son los que dan de verdad las API, con los datos de cuenta quitados.
use super::*;
use KeyState::{Auth, Credit, Format, Limit, Model, Network};

/// 24/12/2026 a las 3:20 UTC.
const NOW: i64 = 1_798_082_400;

fn en(fecha: &str) -> i64 {
    let d = chrono::NaiveDateTime::parse_from_str(fecha, "%Y-%m-%d %H:%M").expect("fecha");
    d.and_utc().timestamp()
}
fn api(estado: u16, cuerpo: Value) -> Fault {
    http(estado, "", &cuerpo, NOW)
}
#[test]
fn api_de_openai() {
    let e = |tipo: &str, codigo: &str, texto: &str| json!({"error":{"message":texto,"type":tipo,"param":null,"code":codigo}});
    for codigo in [
        "credit_balance_exhausted",
        "organization_spend_limit_exceeded",
        "project_spend_limit_exceeded",
        "api_key_spend_limit_exceeded",
        "insufficient_quota",
    ] {
        assert_eq!(api(429, e("", codigo, "")), Credit.into(), "{codigo}");
    }
    let lento = e(
        "requests",
        "rate_limit_exceeded",
        "Rate limit reached for gpt in organization org on requests per min. Please try again in 20s. Visit https://platform.openai.com/account/rate-limits to learn more.",
    );
    assert_eq!(api(429, lento.clone()), Fault::at(Limit, NOW + 20));
    // La cabecera manda sobre el texto.
    assert_eq!(http(429, "45", &lento, NOW), Fault::at(Limit, NOW + 45));
    assert_eq!(
        api(
            401,
            e(
                "invalid_request_error",
                "invalid_api_key",
                "Incorrect API key provided: sk-***."
            )
        ),
        Auth.into()
    );
    assert_eq!(
        api(
            403,
            e("", "", "Country, region, or territory not supported")
        ),
        Auth.into()
    );
    let sin_modelo = e(
        "invalid_request_error",
        "model_not_found",
        "The model `gpt-9` does not exist or you do not have access to it.",
    );
    assert_eq!(api(404, sin_modelo), Model.into());
    assert_eq!(
        api(
            403,
            e(
                "invalid_request_error",
                "model_not_found",
                "Project `proj` does not have access to model `gpt`"
            )
        ),
        Model.into()
    );
    assert_eq!(
        api(
            400,
            e(
                "invalid_request_error",
                "context_length_exceeded",
                "This model's maximum context length is 8192 tokens."
            )
        ),
        Format.into()
    );
    assert_eq!(
        api(
            503,
            e("service_unavailable_error", "server_is_overloaded", "")
        ),
        Network.into()
    );
}
#[test]
fn api_de_anthropic() {
    let e = |tipo: &str, texto: &str| json!({"type":"error","error":{"type":tipo,"message":texto},"request_id":"req"});
    assert_eq!(
        api(
            400,
            e(
                "invalid_request_error",
                "Your credit balance is too low to access the Anthropic API. Please go to Plans & Billing to upgrade or purchase credits."
            )
        ),
        Credit.into()
    );
    assert_eq!(api(402, e("billing_error", "")), Credit.into());
    let mut tope = e(
        "rate_limit_error",
        "You have reached your API usage limits: your organization has crossed its monthly API usage threshold, set based on your organization's API tier. You will regain access on 2027-01-01 at 00:00 UTC.",
    );
    tope["error"]["details"] = json!({"error_code":"enforced_spend_limit_reached"});
    assert_eq!(api(429, tope), Fault::at(Credit, en("2027-01-01 00:00")));
    assert_eq!(
        api(
            400,
            e(
                "invalid_request_error",
                "You have reached your specified workspace API usage limits. You will regain access on 2027-01-01 at 00:00 UTC."
            )
        ),
        Fault::at(Credit, en("2027-01-01 00:00"))
    );
    assert_eq!(
        http(
            429,
            "31",
            &e(
                "rate_limit_error",
                "This request would exceed your organization's rate limit"
            ),
            NOW
        ),
        Fault::at(Limit, NOW + 31)
    );
    assert_eq!(
        api(401, e("authentication_error", "invalid x-api-key")),
        Auth.into()
    );
    assert_eq!(api(403, e("permission_error", "")), Auth.into());
    assert_eq!(
        api(404, e("not_found_error", "model: claude-nada")),
        Model.into()
    );
    assert_eq!(api(413, e("request_too_large", "")), Format.into());
    assert_eq!(
        api(
            400,
            e(
                "invalid_request_error",
                "prompt is too long: 210000 tokens > 200000 maximum"
            )
        ),
        Format.into()
    );
    assert_eq!(
        api(529, e("overloaded_error", "Overloaded")),
        Network.into()
    );
    assert_eq!(
        http(529, "90", &e("overloaded_error", "Overloaded"), NOW),
        Fault::at(Network, NOW + 90)
    );
}
#[test]
fn api_de_gemini() {
    let e = |codigo: u16, estado: &str, texto: &str, detalles: Value| json!({"error":{"code":codigo,"message":texto,"status":estado,"details":detalles}});
    let cuota = "You exceeded your current quota, please check your plan and billing details.";
    let espera = json!({"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"34.07s"});
    let limite = |id: &str| json!({"@type":"type.googleapis.com/google.rpc.QuotaFailure","violations":[{"quotaId":id}]});
    let minuto = json!([
        limite("GenerateRequestsPerMinutePerProjectPerModel"),
        espera
    ]);
    let dia = json!([
        limite("GenerateRequestsPerDayPerProjectPerModel-FreeTier"),
        espera
    ]);
    // La misma frase vale para el límite por minuto: aquí no habla de dinero.
    assert_eq!(
        api(429, e(429, "RESOURCE_EXHAUSTED", cuota, minuto)),
        Fault::at(Limit, NOW + 35)
    );
    assert_eq!(
        api(429, e(429, "RESOURCE_EXHAUSTED", cuota, dia)),
        Limit.into()
    );
    assert_eq!(
        api(
            429,
            e(
                429,
                "RESOURCE_EXHAUSTED",
                "Resource has been exhausted (e.g. check quota).",
                Value::Null
            )
        ),
        Limit.into()
    );
    for (estado, texto) in [
        (
            429,
            "Your prepayment credits are depleted. Please go to AI Studio to manage your project and billing.",
        ),
        (402, "Your prepayment credits are depleted."),
        (429, "Your project has exceeded its monthly spending cap."),
        (
            400,
            "Gemini API free tier is not available in your country. Please enable billing on your project in Google AI Studio.",
        ),
    ] {
        assert_eq!(
            api(estado, e(estado, "", texto, Value::Null)),
            Credit.into(),
            "{texto}"
        );
    }
    let clave =
        json!([{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID"}]);
    assert_eq!(
        api(
            400,
            e(
                400,
                "INVALID_ARGUMENT",
                "API key not valid. Please pass a valid API key.",
                clave
            )
        ),
        Auth.into()
    );
    assert_eq!(
        api(
            403,
            e(
                403,
                "PERMISSION_DENIED",
                "Your API key was reported as leaked. Please use another API key.",
                Value::Null
            )
        ),
        Auth.into()
    );
    assert_eq!(
        api(
            404,
            e(
                404,
                "NOT_FOUND",
                "models/x is not found for API version v1beta, or is not supported for generateContent.",
                Value::Null
            )
        ),
        Model.into()
    );
    assert_eq!(
        api(
            503,
            e(
                503,
                "UNAVAILABLE",
                "The model is overloaded. Please try again later.",
                Value::Null
            )
        ),
        Network.into()
    );
}
#[test]
fn api_de_deepseek() {
    let e = |texto: &str, codigo: &str| json!({"error":{"message":texto,"type":"unknown_error","param":null,"code":codigo}});
    assert_eq!(
        api(402, e("Insufficient Balance", "invalid_request_error")),
        Credit.into()
    );
    assert_eq!(
        api(401, e("Authentication Fails, Your api key is invalid", "")),
        Auth.into()
    );
    assert_eq!(
        api(400, e("Model Not Exist", "invalid_request_error")),
        Model.into()
    );
    assert_eq!(api(422, e("Invalid parameters", "")), Format.into());
    assert_eq!(api(429, e("Rate Limit Reached", "")), Limit.into());
    assert_eq!(api(503, e("Server Overloaded", "")), Network.into());
}
#[test]
fn api_de_mistral() {
    let e = |tipo: &str, codigo: &str, texto: &str| json!({"object":"error","message":texto,"type":tipo,"param":null,"code":codigo});
    assert_eq!(
        api(
            402,
            e(
                "billing_wallet_depleted",
                "2308",
                "Out of credits. Top up your balance to restore access."
            )
        ),
        Credit.into()
    );
    for (tipo, codigo, texto) in [
        (
            "billing_organization_inactive",
            "2305",
            "Organization is inactive.",
        ),
        (
            "billing_api_tier_pending",
            "2306",
            "API tier activation is pending.",
        ),
        (
            "billing_spend_check_denied",
            "2307",
            "Billing spend check denied.",
        ),
    ] {
        assert_eq!(api(403, e(tipo, codigo, texto)), Credit.into());
        // La dirección compatible con OpenAI lo envuelve en `error`.
        assert_eq!(
            api(403, json!({"error": e(tipo, codigo, texto)})),
            Credit.into()
        );
    }
    assert_eq!(
        http(
            429,
            "7",
            &e("rate_limited", "1300", "Rate limit exceeded"),
            NOW
        ),
        Fault::at(Limit, NOW + 7)
    );
    assert_eq!(
        api(
            429,
            e(
                "backend_out_of_capacity",
                "3505",
                "Not enough capacity available for this request, please retry later."
            )
        ),
        Limit.into()
    );
    assert_eq!(api(401, json!({"detail":"Invalid API Key"})), Auth.into());
    assert_eq!(
        api(400, e("invalid_model", "1500", "Invalid model: x")),
        Model.into()
    );
    assert_eq!(
        api(
            400,
            e(
                "invalid_request_prompt_too_long",
                "3059",
                "Prompt 9 > 8 maximum context length"
            )
        ),
        Format.into()
    );
    assert_eq!(
        api(
            422,
            json!({"detail":[{"loc":["body"],"msg":"field required"}]})
        ),
        Format.into()
    );
    assert_eq!(
        api(
            503,
            e("unreachable_backend", "1100", "Internal server error")
        ),
        Network.into()
    );
}
#[test]
fn api_de_xai() {
    let e = |codigo: &str, texto: &str| json!({"code":codigo,"error":texto});
    let gastado = "Your team has either used all available credits or reached its monthly spending limit. To continue making API requests, please purchase more credits or raise your spending limit.";
    for estado in [403, 429] {
        assert_eq!(
            api(estado, e("Some resource has been exhausted", gastado)),
            Credit.into()
        );
    }
    assert_eq!(
        api(
            403,
            e(
                "The caller does not have permission to execute the specified operation",
                "Your newly created team doesn't have any credits or licenses yet."
            )
        ),
        Credit.into()
    );
    assert_eq!(
        api(
            400,
            e(
                "Client specified an invalid argument",
                "Incorrect API key provided: xa***."
            )
        ),
        Auth.into()
    );
    assert_eq!(
        api(
            404,
            e(
                "Some requested entity was not found",
                "The model grok-x does not exist or your team does not have access to it."
            )
        ),
        Model.into()
    );
    assert_eq!(
        api(
            429,
            e(
                "Some resource has been exhausted",
                "Too many requests for team"
            )
        ),
        Limit.into()
    );
}
#[test]
fn api_de_openrouter() {
    let e = |codigo: u16, texto: &str, meta: Value| json!({"error":{"code":codigo,"message":texto,"metadata":meta}});
    assert_eq!(
        api(
            402,
            e(
                402,
                "Insufficient credits. Add more using https://openrouter.ai/settings/credits",
                Value::Null
            )
        ),
        Credit.into()
    );
    // Dinero apartado para otras peticiones en marcha: vuelve enseguida.
    let en_marcha = e(
        402,
        "Insufficient credits",
        json!({"limit_source":"openrouter_in_flight_budget"}),
    );
    assert_eq!(http(402, "12", &en_marcha, NOW), Fault::at(Limit, NOW + 12));
    let tope = e(
        403,
        "Budget exceeded",
        json!({"limit_source":"openrouter_workspace_budget","limit_usd":5,"resets_at":"2027-01-01T00:00:00Z"}),
    );
    assert_eq!(api(403, tope), Fault::at(Credit, en("2027-01-01 00:00")));
    assert_eq!(
        api(403, e(403, "Key limit exceeded (total limit)", Value::Null)),
        Credit.into()
    );
    let filtro = json!({"reasons":["violence"],"flagged_input":"…","provider_name":"x"});
    assert_eq!(
        api(
            403,
            e(
                403,
                "Your chosen model requires moderation and your input was flagged",
                filtro
            )
        ),
        Format.into()
    );
    assert_eq!(
        api(401, e(401, "No auth credentials found", Value::Null)),
        Auth.into()
    );
    assert_eq!(
        api(400, e(400, "x/y is not a valid model ID", Value::Null)),
        Model.into()
    );
    assert_eq!(
        api(404, e(404, "No endpoints found for x/y.", Value::Null)),
        Model.into()
    );
    // `X-RateLimit-Reset`: un instante en milisegundos.
    let diario = e(429, "Rate limit exceeded: free-models-per-day", Value::Null);
    let reset = ((NOW + 3600) * 1000).to_string();
    assert_eq!(
        http(429, &reset, &diario, NOW),
        Fault::at(Limit, NOW + 3600)
    );
    assert_eq!(
        api(502, e(502, "Provider returned error", Value::Null)),
        Network.into()
    );
    // Con HTTP 200, el código del cuerpo hace de estado.
    for (codigo, motivo) in [(429, Limit), (402, Credit), (502, Network), (401, Auth)] {
        assert_eq!(
            api(200, e(codigo, "Provider returned error", Value::Null)),
            motivo.into()
        );
    }
}
#[test]
fn api_de_ollama() {
    assert_eq!(api(402, json!({"error":"payment required"})), Credit.into());
    assert_eq!(
        api(
            403,
            json!({"error":"this model requires a subscription, upgrade for access: https://ollama.com/upgrade"})
        ),
        Credit.into()
    );
    assert_eq!(
        api(
            429,
            json!({"error":"you have reached your weekly usage limit, upgrade for higher limits"})
        ),
        Limit.into()
    );
    assert_eq!(
        api(
            401,
            json!({"error":"unauthorized","signin_url":"https://ollama.com/connect"})
        ),
        Auth.into()
    );
    assert_eq!(
        api(404, json!({"error":"model 'x' not found"})),
        Model.into()
    );
    assert_eq!(
        api(502, json!({"error":"cannot reach ollama cloud"})),
        Network.into()
    );
}
#[test]
fn un_cuerpo_cualquiera_no_da_problemas() {
    for cuerpo in [
        Value::Null,
        json!("texto"),
        json!([1, 2]),
        json!({"error":null}),
        json!({"error":{"code":99999,"message":3,"details":[null, 3, {"retryDelay":"…"}]}}),
        json!({"error":["billing"]}),
    ] {
        for (estado, motivo) in [
            (0, Network),
            (302, Network),
            (400, Format),
            (401, Auth),
            (402, Credit),
            (403, Auth),
            (404, Model),
            (429, Limit),
            (500, Network),
        ] {
            assert_eq!(
                api(estado, cuerpo.clone()),
                motivo.into(),
                "{estado} {cuerpo}"
            );
        }
    }
    for (cabecera, espera) in [
        ("30", 30),
        ("0.2", 1),
        ("Thu, 24 Dec 2026 04:20:00 GMT", 3600),
        ("Thu, 24 Dec 2026 02:20:00 GMT", 0),
        ("0", 0),
        ("-5", 0),
        ("nan", 0),
        ("inf", 0),
        ("99999999999999999999", 0),
        ("pronto", 0),
    ] {
        let esperado = if espera == 0 { 0 } else { NOW + espera };
        assert_eq!(
            http(429, cabecera, &Value::Null, NOW).until,
            esperado,
            "{cabecera}"
        );
    }
    assert!(flagged(&json!({"code":1})) && flagged(&json!("x")));
    assert!(!flagged(&Value::Null) && !flagged(&json!("")) && !flagged(&json!(false)));
}
#[test]
fn el_operario_y_el_crm_se_entienden() {
    for f in [Fault::at(Limit, NOW), Credit.into(), Network.into()] {
        assert_eq!(Fault::read(&f.reply()), f);
    }
}
/// Los que dicen que no hay saldo como otros dicen que la clave es mala o que hay que esperar.
#[test]
fn sin_saldo_dicho_de_otra_manera() {
    for (estado, cuerpo) in [
        // Perplexity.
        (
            401,
            json!({"error":{"message":"You exceeded your current quota, add credits at https://console.perplexity.ai/project/billing."}}),
        ),
        // Kimi.
        (
            429,
            json!({"error":{"type":"exceeded_current_quota_error","message":"Account balance is insufficient or the account has been disabled"}}),
        ),
        // Alibaba Cloud: se acabó la cuota gratuita, y recibos sin pagar.
        (
            403,
            json!({"error":{"code":"AllocationQuota.FreeTierOnly","message":"The free tier of the model has been exhausted."}}),
        ),
        (
            403,
            json!({"error":{"code":"AccessDenied","message":"Access denied, please make sure your account is in good standing."}}),
        ),
    ] {
        assert_eq!(api(estado, cuerpo).state, Credit);
    }
    assert_eq!(
        api(401, json!({"error":{"message":"Invalid API key"}})).state,
        Auth
    );
}
