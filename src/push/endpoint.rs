//! Los servicios de avisos a los que se puede llamar. Un dispositivo dice adónde hay que mandarle los
//! suyos: sin esta lista, cualquiera podría usar el servidor para llamar a otro sitio. Solo valen el
//! servidor exacto y la ruta que usa cada servicio, sin usuario ni puerto.
/// Apple: iPhone, iPad y Safari en el Mac.
pub fn apple(url: &str) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|u| u.split_once('/')) else {
        return false;
    };
    host.ends_with(".push.apple.com")
        && host
            .split('.')
            .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        && !path.is_empty()
        && url.len() < 2048
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'#' | b'\\'))
}
/// Google: Android y los navegadores que derivan de Chrome.
const GOOGLE: [&str; 2] = [
    "https://fcm.googleapis.com/fcm/send/",
    "https://fcm.googleapis.com/wp/",
];
/// Mozilla: Firefox.
const MOZILLA: [&str; 2] = [
    "https://updates.push.services.mozilla.com/wpush/v1/",
    "https://updates.push.services.mozilla.com/wpush/v2/",
];
/// ¿Es una dirección de un servicio de avisos? Detrás de la ruta de Google y de Mozilla solo va la
/// clave del dispositivo: ni otra carpeta, ni parámetros, ni signos codificados.
pub fn service(url: &str) -> bool {
    apple(url)
        || url.len() < 2048
            && GOOGLE
                .iter()
                .chain(&MOZILLA)
                .filter_map(|p| url.strip_prefix(p))
                .any(|key| {
                    key.len() >= 16
                        && key.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'=')
                        })
                })
}
#[test]
fn allowlist() {
    const KEY: &str = "dEmO_123-abc:APA91bExample";
    assert!(apple("https://web.push.apple.com/example"));
    for s in [
        "https://web.push.apple.com/QOexample?x=1",
        "https://fcm.googleapis.com/fcm/send/dEmO_123-abc:APA91bExample",
        "https://fcm.googleapis.com/wp/dEmO_123-abc:APA91bExample",
        "https://updates.push.services.mozilla.com/wpush/v1/gAAAAABexample==",
        "https://updates.push.services.mozilla.com/wpush/v2/gAAAAABexample_-",
    ] {
        assert!(service(s), "{s}")
    }
    for s in [
        "https://web.push.apple.com@example.com/a",
        "https://web.push.apple.com.x/a",
        "http://web.push.apple.com/a",
        "https://127.0.0.1/x",
        "https://push.apple.com/a",
        "https://web.push.apple.com:443/a",
        "https://web.push.apple.com/",
        "https://web.push.apple.com/a#b",
        "https://web.push.apple.com/a\\b",
    ] {
        assert!(!apple(s) && !service(s), "{s}")
    }
    // La misma clave en otro servidor, en otra ruta o con algo de más.
    for start in [
        "http://fcm.googleapis.com/fcm/send/",
        "https://fcm.googleapis.com:443/fcm/send/",
        "https://fcm.googleapis.com:8443/wp/",
        "https://demo@fcm.googleapis.com/wp/",
        "https://demo:clave@fcm.googleapis.com/fcm/send/",
        "https://fcm.googleapis.com@example.com/fcm/send/",
        "https://fcm.googleapis.com.example.com/fcm/send/",
        "https://example.com/https://fcm.googleapis.com/fcm/send/",
        "https://xfcm.googleapis.com/fcm/send/",
        "https://a.fcm.googleapis.com/fcm/send/",
        "https://googleapis.com/fcm/send/",
        "https://storage.googleapis.com/fcm/send/",
        "https://FCM.googleapis.com/fcm/send/",
        "https://fcm.googleapis.com./fcm/send/",
        "https://fcm.googleapis.com\\@example.com/fcm/send/",
        "https://fcm.googleapis.com/",
        "https://fcm.googleapis.com/fcm/",
        "https://fcm.googleapis.com//fcm/send/",
        "https://fcm.googleapis.com/v1/projects/demo/messages:send/",
        "https://fcm.googleapis.com/fcm/send/../../v1/",
        "https://fcm.googleapis.com/fcm/send/%2e%2e/",
        " https://fcm.googleapis.com/fcm/send/",
        "//fcm.googleapis.com/fcm/send/",
        "https://127.0.0.1/fcm/send/",
        "https://[::1]/fcm/send/",
        "https://169.254.169.254/wp/",
        "file:///fcm/send/",
        "https://mozilla.com/wpush/v2/",
        "https://push.services.mozilla.com/wpush/v2/",
        "https://updates.push.services.mozilla.com/wpush/",
        "https://updates.push.services.mozilla.com/wpush/v3/",
        "https://updates.push.services.mozilla.com/v1/",
        "https://updates.push.services.mozilla.com:80/wpush/v2/",
        "https://demo@updates.push.services.mozilla.com/wpush/v2/",
        "https://updates.push.services.mozilla.com.example.com/wpush/v2/",
        "https://wns2-par02p.notify.windows.com/w/?token=",
        "",
    ] {
        let s = format!("{start}{KEY}");
        assert!(!service(&s), "{s}")
    }
    for end in [
        "",
        "corta",
        "dEmO_123-abc:APA91bExample/otra",
        "dEmO_123-abc:APA91bExample?a=1",
        "dEmO_123-abc:APA91bExample#a",
        "dEmO_123-abc:APA91bExample\\a",
        "dEmO_123-abc:APA91bExample..",
        "dEmO_123-abc:APA91b%2Fxample",
        "dEmO_123-abc:APA91b Example",
        "dEmO_123-abc:APA91bExample\n",
        "dEmO_123-abc:APA91bExampleñ",
    ] {
        for start in GOOGLE.iter().chain(&MOZILLA) {
            let s = format!("{start}{end}");
            assert!(!service(&s), "{s:?}")
        }
    }
    assert!(
        service(&format!("{}{}", GOOGLE[0], "a".repeat(1900)))
            && !service(&format!("{}{}", GOOGLE[0], "a".repeat(2048)))
    );
}
