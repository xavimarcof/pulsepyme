//! Lo que ha costado una petición: lo que dice el proveedor o, si no lo dice, lo que ha leído y escrito por
//! su tarifa.
use super::*;

/// Lo que un proveedor dice que ha consumido una petición. Es suyo: se comprueba antes de usarlo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Used {
    /// Tokens que ha leído.
    pub read: u64,
    /// Tokens que ha escrito, con los que haya pensado.
    pub wrote: u64,
    /// Lo que cobra, en dólares, si lo dice.
    pub cost: Option<f64>,
}
/// Más texto que este en una sola petición no es creíble.
const MOST_TOKENS: u64 = 5_000_000;
/// Ni más dinero que este.
const MOST_COST: f64 = 100.0;

impl Used {
    /// Lo que viene en una respuesta. Cada formato lo cuenta a su manera, y no todos lo cuentan.
    pub fn found(data: &Value) -> Self {
        let n = |v: &Value| v.as_u64().filter(|n| *n <= MOST_TOKENS).unwrap_or(0);
        // Google: lo pensado va aparte de lo escrito, y se cobra igual.
        let g = &data["usageMetadata"];
        if g.is_object() {
            return Self {
                read: n(&g["promptTokenCount"]),
                wrote: n(&g["candidatesTokenCount"]) + n(&g["thoughtsTokenCount"]),
                cost: None,
            };
        }
        let u = &data["usage"];
        let read = n(&u["prompt_tokens"]).max(n(&u["input_tokens"]));
        let wrote = n(&u["completion_tokens"]).max(n(&u["output_tokens"]));
        let cost = [&u["cost"], &u["cost"]["total_cost"], &u["estimated_cost"]]
            .into_iter()
            .find_map(Value::as_f64)
            // xAI lo da en una moneda propia: diez mil millones hacen un dólar.
            .or_else(|| u["cost_in_usd_ticks"].as_f64().map(|t| t / 1e10));
        Self {
            read,
            // Alguno no suma lo pensado a lo escrito, pero sí al total.
            wrote: wrote.max(n(&u["total_tokens"]).saturating_sub(read)),
            cost: cost.filter(|c| (0.0..=MOST_COST).contains(c)),
        }
    }
}
/// Lo que ha costado, en millonésimas de euro. Nada si no se puede saber: no lo dice y no hay tarifa. Un
/// dólar se cuenta como un euro: vale algo menos, y así no se queda corto por el cambio.
pub(super) fn cost(p: Option<&Provider>, model: &str, used: &Used) -> Option<i64> {
    let micros = |n: f64| Some(n.ceil() as i64);
    if let Some(c) = used.cost {
        return micros(c * 1e6);
    }
    // Con uno de los dos a cero falta algo: no hay petición sin pregunta ni respuesta.
    if used.read == 0 || used.wrote == 0 {
        return None;
    }
    // La tarifa va en dólares por millón de tokens: por tokens, millonésimas.
    let [read, wrote] = p?.rate(model)?;
    micros(used.read as f64 * read + used.wrote as f64 * wrote)
}
/// Lo mismo, para un agente con su propia clave: su proveedor se conoce por la dirección a la que llama.
pub(crate) fn cost_at(api: &Api, used: &Used) -> Option<i64> {
    let p = match api.kind {
        Kind::OpenAi | Kind::Responses => provider("openai"),
        Kind::Anthropic => provider("anthropic"),
        Kind::Gemini => provider("gemini"),
        _ => CATALOG.iter().find(|p| !p.local && p.url == api.url),
    };
    cost(p, &api.model, used)
}
impl Provider {
    /// La tarifa de un modelo. Algunos cobran más a partir de cien mil tokens de pregunta: aquí no se llega,
    /// porque una petición no pasa de 250.000 bytes. Vale también la de su versión con fecha: «modelo-2026-10-01» es «modelo».
    fn rate(&self, model: &str) -> Option<[f64; 2]> {
        let dated = |id: &str| {
            let rest = model.strip_prefix(id).and_then(|r| r.strip_prefix("-20"));
            rest.is_some_and(|r| r.len() >= 6 && r.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        };
        let exact = self.precios.get(model);
        exact
            .or_else(|| {
                self.precios
                    .iter()
                    .find(|(id, _)| dated(id))
                    .map(|(_, r)| r)
            })
            .copied()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cada_uno_cuenta_su_consumo_a_su_manera() {
        let found = |v: Value| {
            let u = Used::found(&v);
            (u.read, u.wrote, u.cost)
        };
        let abierto =
            json!({"usage":{"prompt_tokens":100,"completion_tokens":20,"total_tokens":120}});
        assert_eq!(found(abierto), (100, 20, None));
        // Lo pensado, solo en el total.
        let aparte = json!({"usage":{"prompt_tokens":100,"completion_tokens":20,"total_tokens":420,"cost_in_usd_ticks":25_000_000}});
        assert_eq!(found(aparte), (100, 320, Some(0.0025)));
        let anthropic = json!({"usage":{"input_tokens":9,"output_tokens":3}});
        assert_eq!(found(anthropic), (9, 3, None));
        let google = json!({"usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":3,"thoughtsTokenCount":40}});
        assert_eq!(found(google), (9, 43, None));
        let dicho = json!({"usage":{"prompt_tokens":9,"completion_tokens":3,"cost":0.004}});
        assert_eq!(found(dicho), (9, 3, Some(0.004)));
        let partido =
            json!({"usage":{"prompt_tokens":9,"completion_tokens":3,"cost":{"total_cost":0.004}}});
        assert_eq!(found(partido), (9, 3, Some(0.004)));
        // Lo que no se puede creer es como si no lo dijera.
        for raro in [
            json!({}),
            json!({"usage":"mucho"}),
            json!({"usage":{"prompt_tokens":-4,"completion_tokens":1e30,"cost":-1}}),
            json!({"usage":{"prompt_tokens":9_000_000_000u64,"cost":5000}}),
        ] {
            assert_eq!(found(raro.clone()), (0, 0, None), "{raro}");
        }
    }
    #[test]
    fn se_cobra_lo_que_dice_o_lo_que_marca_su_tarifa() {
        let p = Provider {
            precios: [("m-1".to_owned(), [0.5, 2.0])].into(),
            ..Default::default()
        };
        let used = |read, wrote, cost| Used { read, wrote, cost };
        assert_eq!(cost(Some(&p), "m-1", &used(1000, 100, None)), Some(700));
        assert_eq!(
            cost(Some(&p), "m-1-2026-10-01", &used(1000, 100, None)),
            Some(700)
        );
        assert_eq!(
            cost(Some(&p), "m-1", &used(1000, 100, Some(0.01))),
            Some(10_000)
        );
        assert_eq!(cost(None, "otro", &used(0, 0, Some(0.0))), Some(0));
        for (model, u) in [
            ("m-1-grande", used(1000, 100, None)),
            ("m-10", used(1000, 100, None)),
            ("m-1", used(1000, 0, None)),
            ("m-1", Used::default()),
        ] {
            assert_eq!(cost(Some(&p), model, &u), None, "{model}");
        }
    }
    #[test]
    fn las_tarifas_del_catalogo_se_pueden_creer() {
        for p in CATALOG.iter() {
            for (model, [read, wrote]) in &p.precios {
                let fine = |n: &f64| (0.0..=500.0).contains(n);
                assert!(fine(read) && fine(wrote), "{} {model}", p.clave);
            }
            assert!(!p.local || p.precios.is_empty(), "{}", p.clave);
        }
    }
}
