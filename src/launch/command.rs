//! Las órdenes que escribe quien administra el servidor. Se explican solas y acaban diciendo qué hacer.
use super::{Settings, copies, jobs, keys, news};
use crate::{Res, admin, err};
use chrono::{Local, TimeZone};
use serde_json::json;
use std::{
    io::{IsTerminal, Write},
    path::Path,
};

const HELP: &str = "\
PulsePyme, un CRM para pequeñas empresas y autónomos.

  pulsepyme                     lo pone todo en marcha
  pulsepyme estado              cómo va cada pieza y cuándo fue la última copia
  pulsepyme enlace [CORREO]     un enlace para estrenarlo, o para volver a entrar si has perdido el acceso
  pulsepyme copia [ARCHIVO]     hace una copia de seguridad ahora mismo («-» la saca por la salida)
  pulsepyme copias              las copias que hay
  pulsepyme clave               la clave que abre las copias: apúntala fuera de este servidor
  pulsepyme restaurar ARCHIVO   deja la instalación como estaba en esa copia
  pulsepyme version

Se configura con variables. La única que casi siempre hace falta es PULSEPYME_DIRECCION, la dirección con la
que se abrirá: http://localhost:8080 para probarlo, o https://crm.tuempresa.com en un servidor. Las demás
están en ";

/// Lo que deja en el equipo el instalador. Va dentro del programa para que siempre sean de la misma versión.
fn order(kind: Option<&str>) -> Res<String> {
    Ok(match kind {
        None => include_str!("../../instalacion/orden.sh").into(),
        Some("nativa") => include_str!("../../instalacion/orden-nativa.sh")
            .replace("__PROYECTO__", super::PROJECT),
        Some("servicio") => include_str!("../../instalacion/pulsepyme.service")
            .replace("__PROYECTO__", super::PROJECT),
        _ => return Err("No existe esa orden".into()),
    })
}

/// Las órdenes de este módulo. Nada, si es de otro.
pub(crate) fn run(name: &str, args: &[String]) -> Option<Res<()>> {
    let most = usize::from(matches!(name, "enlace" | "copia" | "restaurar"));
    if matches!(name, "ayuda" | "orden" | "estado" | "copias") {
        // Si quien lee cierra antes (`pulsepyme estado | head`), se acaba sin protestar.
        // SAFETY: todavía no hay más que un hilo, y estas órdenes solo escriben en la salida.
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    }
    Some(match name {
        "ayuda" | "-h" | "--help" | "help" => {
            println!("{HELP}{}/blob/main/docs/configuracion.md", super::PROJECT);
            Ok(())
        }
        "version" | "-V" | "--version" => {
            println!("pulsepyme {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        // Lo que usa el instalador: la orden que deja en el equipo, y si lo que se ha elegido vale.
        "orden" => order(args.first().map(String::as_str)).map(|text| print!("{text}")),
        "comprobar" => Settings::load().map(|s| println!("{}", s.origin)),
        "estado" | "enlace" | "copia" | "copias" | "clave" | "restaurar" | "salud"
        | "novedades" => {
            if args.len() > most {
                return Some(Err("Sobran palabras. Mira «pulsepyme ayuda»".into()));
            }
            work(name, args.first().map(String::as_str))
        }
        _ => return None,
    })
}
fn work(name: &str, arg: Option<&str>) -> Res<()> {
    let s = Settings::load()?;
    // Las órdenes hablan con el CRM en marcha igual que él habla consigo mismo.
    // SAFETY: todavía no hay más que un hilo.
    unsafe {
        std::env::set_var("CRM_RUN", &s.run);
        std::env::set_var("CREDENTIALS_DIRECTORY", keys::folder(&s));
    }
    match name {
        "estado" => state(&s),
        "enlace" => link(arg),
        "copia" => copy(&s, arg),
        "copias" => list(&s),
        "clave" => key(&s),
        "restaurar" => restore(&s, arg.ok_or("Di qué copia: pulsepyme restaurar ARCHIVO")?),
        "salud" => health(&s),
        _ => {
            match news::fetch(&s)? {
                Some(r) => println!("Hay una versión nueva, la {}: {}", r.version, r.url),
                None => println!("Tienes la última versión, la {}", env!("CARGO_PKG_VERSION")),
            }
            Ok(())
        }
    }
}
fn when(at: i64) -> String {
    match Local.timestamp_opt(at, 0).single() {
        Some(t) if at > 0 => t.format("%d/%m/%Y a las %H:%M").to_string(),
        _ => "nunca".into(),
    }
}
fn state(s: &Settings) -> Res<()> {
    println!("PulsePyme {} · {}/crm", env!("CARGO_PKG_VERSION"), s.origin);
    let Some(rows) = super::board() else {
        return Err("no está en marcha".into());
    };
    let status = admin::call("status".into());
    // Sin buzones no hace falta lo que necesita el correo.
    let mail = status.as_ref().map_or(true, |v| v["mail"] != false);
    let fine = |r: &super::board::Row| r.fine || r.lacks && !mail;
    for (key, row) in &rows {
        let mark = match row.fine {
            _ if key == super::board::OPEN => "ojo ",
            true => "bien",
            false if fine(row) => "—   ",
            false => "MAL ",
        };
        let mut line = format!("  {mark}  {}", row.name);
        if row.last > 0 || row.next > 0 {
            line += &format!(
                " · última vez: {} · próxima: {}",
                when(row.last),
                when(row.next)
            )
        }
        if !row.note.is_empty() {
            line += &format!("\n        {}", row.note)
        }
        println!("{line}");
    }
    if let Ok(v) = &status
        && v["claimed"] == false
    {
        println!("\nNadie lo ha estrenado todavía. Pide el enlace con: pulsepyme enlace")
    }
    if let Some(r) = super::latest() {
        println!("\nHay una versión nueva, la {}: {}", r.version, r.url)
    }
    // El tablón lo escribe el arranque: que el proceso esté vivo no quiere decir que conteste.
    if let Err(why) = &status {
        Err(format!("el CRM no responde: {why}"))
    } else if rows.values().all(fine) {
        Ok(())
    } else {
        Err("hay algo que no va bien".into())
    }
}
/// Lo que se enseña la primera vez.
pub(super) fn welcome(url: &str) -> String {
    let line = "─".repeat(72);
    format!(
        "\n{line}\n  PulsePyme está listo. Ábrelo con este enlace para crear tu cuenta:\n\n  {url}\n\n  Vale una vez y caduca en 24 horas. Si se te pasa, pide otro: pulsepyme enlace\n{line}\n"
    )
}
fn link(login: Option<&str>) -> Res<()> {
    let v = admin::call(json!({"name":"link","login":login}))?;
    let url = v["url"].as_str().unwrap_or_default();
    match v["who"].as_str() {
        None => println!("{}", welcome(url)),
        Some(who) => println!(
            "\nEnlace de {who} para volver a entrar. Vale una vez y caduca en 24 horas; no lo mandes por correo:\n\n  {url}\n"
        ),
    }
    Ok(())
}
fn copy(s: &Settings, to: Option<&str>) -> Res<()> {
    let path = copies::create(s, jobs::days()?)?;
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    match to {
        None => println!("{}", path.display()),
        Some("-") => {
            let mut file = std::fs::File::open(&path).map_err(err)?;
            std::io::copy(&mut file, &mut std::io::stdout()).map_err(err)?;
        }
        Some(to) => {
            std::fs::copy(&path, to).map_err(|e| format!("No se puede escribir en {to}: {e}"))?;
            println!("{to} · {}", weight(size(Path::new(to))))
        }
    }
    Ok(())
}
fn weight(bytes: u64) -> String {
    match bytes {
        0..=999_999 => format!("{} kB", bytes.div_ceil(1000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6).replace('.', ","),
    }
}
fn list(s: &Settings) -> Res<()> {
    let all = copies::list(s);
    if all.is_empty() {
        println!("Todavía no hay ninguna. Haz una con: pulsepyme copia");
        return Ok(());
    }
    for c in all {
        let name = c.path.file_name().unwrap_or_default();
        println!("{} · {}", name.display(), weight(c.size))
    }
    Ok(())
}
fn key(s: &Settings) -> Res<()> {
    let key = keys::text(s, keys::COPIES)?;
    if std::io::stdout().is_terminal() {
        println!(
            "\n  {key}\n\nCon ella y una copia se recupera todo en cualquier servidor. Apúntala fuera de este: si se pierden los\ndos a la vez, las copias no se pueden abrir."
        )
    } else {
        println!("{key}")
    }
    Ok(())
}
fn restore(s: &Settings, copy: &str) -> Res<()> {
    let copy = Path::new(copy);
    let given = std::env::var("PULSEPYME_CLAVE_COPIA").ok();
    let result = match copies::restore(s, copy, given.as_deref()) {
        Err(e) if e == super::age::WRONG && given.is_none() && std::io::stdin().is_terminal() => {
            print!("Clave de las copias: ");
            std::io::stdout().flush().map_err(err)?;
            let mut typed = String::new();
            std::io::stdin().read_line(&mut typed).map_err(err)?;
            copies::restore(s, copy, Some(&typed))
        }
        r => r,
    }?;
    println!("Hecho. Ya puedes ponerlo en marcha.");
    if let Some(aside) = result {
        println!(
            "Lo que había antes está en {}. Bórralo cuando compruebes que todo está bien.",
            aside.display()
        )
    }
    Ok(())
}
/// Para quien lo vigila desde fuera (Docker): ¿contesta el CRM?
fn health(s: &Settings) -> Res<()> {
    answers(s)?;
    let door = s
        .plain
        .replace("[::]", "127.0.0.1")
        .replace("0.0.0.0", "127.0.0.1");
    std::net::TcpStream::connect(&door).map_err(|_| "la entrada no contesta")?;
    Ok(())
}
/// ¿Atiende el CRM? Se le pide algo que no toca los datos.
pub(super) fn answers(s: &Settings) -> Res<()> {
    use std::io::Read;
    let mut web = std::os::unix::net::UnixStream::connect(s.socket("web"))
        .map_err(|_| "no está en marcha")?;
    let wait = Some(std::time::Duration::from_secs(5));
    web.set_read_timeout(wait).map_err(err)?;
    // Con el nombre por el que se abre: en la prueba local no atiende a ningún otro.
    let host = s.origin.split("://").nth(1).unwrap_or_default();
    web.write_all(format!("GET /crm/app/icono.svg HTTP/1.0\r\nhost: {host}\r\n\r\n").as_bytes())
        .map_err(err)?;
    let mut head = [0; 12];
    web.read_exact(&mut head)
        .map_err(|_| "el CRM no contesta")?;
    if &head[9..] != b"200" {
        return Err("el CRM no contesta bien".into());
    }
    Ok(())
}
