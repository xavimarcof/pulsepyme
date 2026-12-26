//! ¿Hay una versión nueva? Una vez al día se pregunta a la página del proyecto cuál es la última. No se
//! manda nada de esta instalación, y se puede quitar con PULSEPYME_AVISO_VERSIONES=no.
use super::{PROJECT, Settings, jail::Jail};
use crate::{Res, err};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::PathBuf, time::Duration};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Release {
    pub version: String,
    pub url: String,
}
pub(super) fn wanted() -> bool {
    std::env::var("PULSEPYME_AVISO_VERSIONES").as_deref() != Ok("no")
}
/// `pulsepyme novedades`
pub(super) fn fetch(s: &Settings) -> Res<Option<Release>> {
    let path = s.run.join("version.json");
    Jail {
        write: vec![s.run.clone()],
        network: true,
        ..Default::default()
    }
    .close()?;
    let api = PROJECT.replace("https://github.com/", "https://api.github.com/repos/");
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(2)
        .build();
    let mut raw = String::new();
    (ureq::Agent::new_with_config(config).get(format!("{api}/releases/latest")))
        .header("user-agent", "pulsepyme")
        .header("accept", "application/vnd.github+json")
        .call()
        .map_err(err)?
        .into_body()
        .into_reader()
        .take(1 << 20)
        .read_to_string(&mut raw)
        .map_err(err)?;
    let v: serde_json::Value = serde_json::from_str(&raw).map_err(err)?;
    let version = (v["tag_name"].as_str().unwrap_or_default())
        .trim_start_matches('v')
        .to_owned();
    if number(&version).is_none() {
        return Err("La respuesta no trae ninguna versión".into());
    }
    let url = format!("{PROJECT}/releases/tag/v{version}");
    let found = Release { version, url };
    super::write_private(&path, &serde_json::to_vec(&found).map_err(err)?)?;
    Ok(newer(found))
}
/// «1.2.3» o «1.2.3-beta.4». Una beta va antes que su versión definitiva.
fn number(text: &str) -> Option<(u32, u32, u32, u32)> {
    let (text, beta) = match text.split_once("-beta.") {
        Some((text, n)) => (text, n.parse().ok()?),
        None => (text, u32::MAX),
    };
    let mut parts = text.split('.').map(|p| p.parse().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??, beta);
    parts.next().is_none().then_some(v)
}
fn newer(r: Release) -> Option<Release> {
    (number(&r.version)? > number(env!("CARGO_PKG_VERSION"))?).then_some(r)
}
/// La versión nueva que se haya visto, si la hay.
pub(crate) fn latest() -> Option<Release> {
    let path = PathBuf::from(std::env::var_os("CRM_RUN")?).join("version.json");
    newer(serde_json::from_slice(&std::fs::read(path).ok()?).ok()?)
}
#[test]
fn versions() {
    let r = |v: &str| {
        newer(Release {
            version: v.into(),
            url: String::new(),
        })
    };
    assert!(
        r("999.0.0").is_some() && r(env!("CARGO_PKG_VERSION")).is_none() && r("0.0.1").is_none()
    );
    assert!(number("1.10.0") > number("1.9.3"));
    assert!(number("0.1.0") > number("0.1.0-beta.10"));
    assert!(number("0.1.0-beta.10") > number("0.1.0-beta.9"));
    assert!(number("0.1.1-beta.1") > number("0.1.0"));
    for bad in [
        "",
        "1.0",
        "1.0.0-beta",
        "1.0.0-beta.x",
        "1.0.0-rc.1",
        "1.0.0.0",
        "v1.0.0",
    ] {
        assert!(number(bad).is_none(), "{bad}")
    }
}
