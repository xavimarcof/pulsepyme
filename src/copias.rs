//! Las copias de seguridad, para quien tiene la propiedad: cuáles hay, hacer otra, llevarse una y apuntar la
//! clave que las abre. Hacerlas y guardarlas es cosa del arranque (`launch::copies`); aquí se le piden.
use crate::{
    Res, admin,
    launch::{self, Row},
};
use serde::Deserialize;

pub(crate) mod pages;

#[derive(Deserialize)]
pub(crate) struct Copy {
    pub name: String,
    pub size: u64,
    /// Cuándo se hizo, en segundos.
    pub made: i64,
}
#[derive(Deserialize)]
pub(crate) struct Shelf {
    /// De la más reciente a la más antigua.
    pub copies: Vec<Copy>,
    /// Cuántos días se guardan.
    pub days: u64,
    pub folder: String,
}
async fn ask(op: &'static str) -> Res<serde_json::Value> {
    tokio::task::spawn_blocking(move || admin::copies(op))
        .await
        .map_err(crate::err)?
}
pub(crate) async fn shelf() -> Res<Shelf> {
    serde_json::from_value(ask("list").await?).map_err(crate::err)
}
/// Hace una ahora. Puede tardar: vuelve cuando está hecha y comprobada.
pub(crate) async fn make() -> Res<()> {
    ask("make").await.map(|_| ())
}
pub(crate) async fn key() -> Res<String> {
    let v = ask("key").await?;
    v["key"]
        .as_str()
        .map(str::to_owned)
        .ok_or("Sin clave".into())
}
/// ¿Es la clave que alguien ha apuntado la que abre las copias?
fn same(written: &str, key: &str) -> bool {
    use subtle::ConstantTimeEq;
    let [a, b] = [written, key].map(launch::tidy);
    !b.is_empty() && a.as_bytes().ct_eq(b.as_bytes()).into()
}
/// Cómo van, según el arranque. Nada, si esta instalación no las hace él.
pub(crate) fn state() -> Option<Row> {
    launch::board()?.remove("copia")
}
/// Un nombre de copia, y nada que se le parezca.
fn named(name: &str) -> bool {
    name.len() < 80
        && name.starts_with("pulsepyme-")
        && name.ends_with(".tar.gz.age")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b))
}
#[test]
fn only_copies() {
    assert!(named("pulsepyme-20260115-031500.tar.gz.age"));
    for bad in [
        "../claves/copias.clave",
        "pulsepyme-/../x.tar.gz.age",
        "otra.tar.gz.age",
        "",
    ] {
        assert!(!named(bad), "{bad}")
    }
}
#[test]
fn the_key_as_someone_wrote_it() {
    let key = "0A1BC-DEFGH-JKMNP-QRSTV-WXYZ2-34567";
    assert!(same("oa1bc defgh jkmnp qrstv wxyz2 34567", key));
    assert!(!same("0A1BC-DEFGH-JKMNP-QRSTV-WXYZ2-34568", key));
    assert!(!same("0A1BC-DEFGH", key) && !same("", key) && !same("", ""));
}
