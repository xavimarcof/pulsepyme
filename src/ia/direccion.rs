//! Dónde está cada proveedor: en la dirección del catálogo o, si es un servidor propio, en la que ha
//! escrito quien administra.
use super::*;
use bots::provider::Home;

/// Las direcciones de un proveedor para una petición.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Place {
    /// Donde se pide un texto.
    pub write: String,
    pub models: String,
    /// La dirección propia, si es un servidor de la empresa.
    pub home: String,
}
impl Provider {
    /// ¿Se le puede escribir una dirección?
    pub(super) fn asks_address(&self) -> bool {
        self.local || !self.zona.is_empty()
    }
    /// La que se propone. Dentro de un contenedor, «localhost» es el propio contenedor: el ordenador que
    /// lo aloja tiene otro nombre.
    pub(super) fn suggested(&self) -> String {
        if !self.local {
            String::new()
        } else if boxed() {
            self.url.replace("//localhost:", "//host.docker.internal:")
        } else {
            self.url.clone()
        }
    }
    /// Lo que se ha escrito, ya completo y comprobado. Vacío si vale la del catálogo.
    pub(super) fn address(&self, written: &str) -> Check<String> {
        let written = written.trim().trim_end_matches('/');
        if self.local {
            let url = match written {
                "" => self.suggested(),
                w if w.contains("://") => w.to_owned(),
                w => format!("http://{w}"),
            };
            let mut url = url
                .strip_suffix("/chat/completions")
                .unwrap_or(&url)
                .to_owned();
            // Casi todos contestan en /v1, y es lo que más se olvida.
            if url
                .split_once("://")
                .is_some_and(|(_, rest)| !rest.contains('/'))
            {
                url += "/v1"
            }
            return match Home::read(&url) {
                Some(_) => Ok(url),
                None if written.is_empty() => Err("Escribe la dirección de tu servidor"),
                None => Err(
                    "Esa dirección no vale. Escríbela como http://localhost:11434/v1: con http:// solo si está en este equipo o en tu red, y si está en internet, con https://",
                ),
            };
        }
        if self.zona.is_empty() || written.is_empty() {
            return Ok(String::new());
        }
        let host = written.trim_start_matches("https://").split('/').next();
        let url = format!("https://{}", host.unwrap_or_default());
        if url.ends_with(&self.zona) && url_ok(&url) {
            Ok(url)
        } else {
            Err("Esa dirección no es de este proveedor. Cópiala de su consola")
        }
    }
    pub(super) fn place(&self, own: &str) -> Place {
        if self.local {
            return Place {
                write: format!("{own}/chat/completions"),
                models: format!("{own}/models"),
                home: own.to_owned(),
            };
        }
        // En otra región, la misma ruta en otra máquina.
        let moved = |url: &str| match url.splitn(4, '/').nth(3) {
            Some(path) if !own.is_empty() => format!("{own}/{path}"),
            _ => url.to_owned(),
        };
        Place {
            write: moved(&self.url),
            models: moved(&self.modelos_url),
            home: String::new(),
        }
    }
    /// ¿Tiene cuentas gratuitas y no se sabe cuál es esta? Entonces se pregunta.
    pub(super) fn may_be_free(&self) -> bool {
        !self.gratis.is_empty() && self.gratis_modelo.is_empty()
    }
    /// ¿Contesta sin cobrar? Consta de un programa de este equipo o de su red, de un modelo gratuito y de una
    /// cuenta que lo es porque lo ha dicho quien administra. Lo demás se cuenta como gasto: también otro
    /// servidor compatible, que puede estar pasando las preguntas a un servicio de pago.
    fn free(&self, k: &Key, model: &str) -> bool {
        let near = || Home::read(&k.url).is_some_and(|h| !h.may_be_far());
        k.free
            || self.local && self.gratis.is_empty() && near()
            || !self.gratis_modelo.is_empty() && model == self.gratis_modelo
    }
}
impl Data {
    /// ¿Se le puede preguntar sin gastar presupuesto?
    pub(super) fn free(&self, pick: &Pick) -> bool {
        let known = provider(&pick.provider).zip(self.keys.get(&pick.provider));
        known.is_some_and(|(p, k)| {
            p.free(
                k,
                if pick.model.is_empty() {
                    &k.model
                } else {
                    &pick.model
                },
            )
        })
    }
}
pub(super) fn boxed() -> bool {
    ["/.dockerenv", "/run/.containerenv"]
        .iter()
        .any(|p| std::path::Path::new(p).exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catalog(key: &str) -> &'static Provider {
        provider(key).expect("proveedor")
    }
    #[test]
    fn un_servidor_propio_se_escribe_como_salga() {
        let p = catalog("ollama-local");
        for (written, read) in [
            ("http://localhost:11434/v1", "http://localhost:11434/v1"),
            ("localhost:11434", "http://localhost:11434/v1"),
            (" 192.168.1.20:11434/v1/ ", "http://192.168.1.20:11434/v1"),
            (
                "http://localhost:11434/v1/chat/completions",
                "http://localhost:11434/v1",
            ),
            (
                "https://ia.oficina.example/api",
                "https://ia.oficina.example/api",
            ),
        ] {
            assert_eq!(p.address(written).as_deref(), Ok(read), "{written}");
        }
        assert!(p.address("").is_ok_and(|u| u.ends_with(":11434/v1")));
        for written in [
            "http://8.8.8.8:11434/v1",
            "169.254.169.254",
            "ftp://localhost/v1",
            "http://localhost:11434/v1?x=1",
            "una dirección",
        ] {
            assert!(p.address(written).is_err(), "{written}");
        }
        assert!(catalog("compatible").address("").is_err());
        assert_eq!(
            p.place("http://localhost:11434/v1"),
            Place {
                write: "http://localhost:11434/v1/chat/completions".into(),
                models: "http://localhost:11434/v1/models".into(),
                home: "http://localhost:11434/v1".into(),
            }
        );
    }
    #[test]
    fn los_demas_no_admiten_otra_direccion() {
        let p = catalog("openai");
        assert_eq!(p.address("http://localhost:11434/v1").as_deref(), Ok(""));
        assert_eq!(p.place("").write, p.url);
        assert!(p.place("").home.is_empty());
        let p = catalog("qwen");
        let own = "https://ws-1.eu-central-1.maas.aliyuncs.com";
        for written in [own, &format!("{own}/compatible-mode/v1"), &own[8..]] {
            assert_eq!(p.address(written).as_deref(), Ok(own));
        }
        assert_eq!(
            p.place(own).write,
            format!("{own}/compatible-mode/v1/chat/completions")
        );
        assert_eq!(p.place(own).models, format!("{own}/api/v1/models"));
        for written in [
            "https://maas.aliyuncs.com.otro.example",
            "http://localhost:11434",
            "https://x@ws-1.maas.aliyuncs.com",
        ] {
            assert!(p.address(written).is_err(), "{written}");
        }
    }
    #[test]
    fn lo_que_no_consta_que_sea_gratis_se_cuenta_como_gasto() {
        let mut d = Data::default();
        let mut put = |key: &str, url: &str, free| {
            let k = Key {
                url: url.into(),
                model: "m-1".into(),
                free,
                ..Default::default()
            };
            d.keys.insert(key.into(), k);
        };
        put("ollama-local", "http://localhost:11434/v1", false);
        put("lmstudio", "https://ia.oficina.example:443/v1", false);
        put("compatible", "http://localhost:4000/v1", false);
        put("openai", "", false);
        put("groq", "", true);
        put("openrouter", "", false);
        let free = |provider: &str, model: &str| {
            d.free(&Pick {
                provider: provider.into(),
                model: model.into(),
            })
        };
        assert!(
            free("ollama-local", "") && free("groq", "") && free("openrouter", "openrouter/free")
        );
        assert!(!free("lmstudio", ""), "puede estar en internet");
        assert!(!free("compatible", "") && !free("openai", "") && !free("openrouter", ""));
        assert!(!free("mistral", ""), "sin conectar no consta");
        // Solo se pregunta donde hay cuentas gratuitas y no se ve en el modelo.
        let asks = |key: &str| catalog(key).may_be_free();
        assert!(asks("groq") && asks("cohere") && asks("qwen") && asks("compatible"));
        assert!(!asks("openai") && !asks("openrouter") && !asks("ollama-local"));
    }
}
