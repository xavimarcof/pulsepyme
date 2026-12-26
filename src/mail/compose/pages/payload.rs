//! Lo que llega de un formulario del redactor: sus campos y los archivos elegidos, en los dos formatos
//! en que los manda un navegador.
use super::*;
use axum::extract::{FromRequest, Multipart, Request};

/// Lo que pueden ocupar juntos los campos. El mensaje tiene su propio tope, más bajo.
const TEXT: usize = 3 << 20;
/// Y uno solo, para que un mensaje desmedido no deje fuera a los que vienen detrás.
const FIELD: usize = TEXT - (64 << 10);
/// Campos y archivos de una petición. El redactor no llega a cincuenta.
const PARTS: usize = 200;
/// Lo que se llega a leer de una petición. Lo que no cabe se tira según llega: contestar antes de que
/// el navegador termine de enviarlo dejaría a la persona sin respuesta.
const READ: u64 = 200 << 20;

#[derive(Default)]
pub(super) struct Load {
    pub(super) pairs: Vec<(String, String)>,
    pub(super) files: Vec<Upload>,
}
/// Lee la petición. De los archivos se quedan los que quepan juntos en `room`.
pub(super) async fn read(req: Request, room: u64) -> Result<Load, StatusCode> {
    let kind = req.headers().get("content-type");
    let kind = kind.and_then(|v| v.to_str().ok()).unwrap_or_default();
    if kind.starts_with("multipart/form-data") {
        let form = Multipart::from_request(req, &()).await;
        return Ok(parts(form.map_err(|_| StatusCode::BAD_REQUEST)?, room).await);
    }
    let (head, body) = req.into_parts();
    let text = axum::body::to_bytes(body, TEXT).await;
    let text = text.map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let Form(pairs) = Form::from_request(Request::from_parts(head, text.into()), &())
        .await
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    Ok(Load {
        pairs,
        files: vec![],
    })
}
/// Los campos van delante de los archivos: si uno se corta a medias, lo escrito ya está aquí.
async fn parts(mut form: Multipart, room: u64) -> Load {
    let mut out = Load::default();
    let (mut seen, mut text, mut kept) = (0, 0, 0);
    for _ in 0..PARTS {
        let Ok(Some(mut field)) = form.next_field().await else {
            break;
        };
        let short = |s: &str| s.chars().take(300).collect::<String>();
        let name = short(field.name().unwrap_or_default());
        let file = field.file_name().map(short);
        let mut data = vec![];
        let (mut size, mut whole) = (0u64, true);
        let left = match file {
            Some(_) => room.saturating_sub(kept),
            None => (TEXT - text).min(FIELD) as u64,
        };
        loop {
            match field.chunk().await {
                Ok(Some(c)) => {
                    seen += c.len() as u64;
                    size += c.len() as u64;
                    if size <= left {
                        data.extend_from_slice(&c)
                    } else if file.is_some() {
                        data = vec![];
                        whole = false;
                    } else {
                        // De un texto desmedido vuelve lo que cabe.
                        let room = left as usize - data.len();
                        data.extend_from_slice(&c[..room.min(c.len())])
                    }
                    if seen > READ {
                        return out.with(file, size);
                    }
                }
                Ok(None) => break,
                Err(_) => return out.with(file, size),
            }
        }
        match file {
            // Un campo de archivo sin elegir llega vacío y sin nombre.
            Some(f) if f.is_empty() && size == 0 => {}
            Some(f) => {
                kept += data.len() as u64;
                out.files.push(Upload {
                    name: f,
                    size,
                    data: whole.then_some(data),
                })
            }
            None => {
                text += data.len();
                out.pairs
                    .push((name, String::from_utf8_lossy(&data).into_owned()))
            }
        }
    }
    out
}
impl Load {
    pub(super) fn of(&self, key: &str) -> &str {
        let one = self.pairs.iter().find(|(k, _)| k == key);
        one.map_or("", |(_, v)| v.as_str())
    }
    /// ¿Se abrió el formulario para otra persona? Los de antes de este cambio no lo dicen.
    pub(super) fn written_by_other(&self, me: &Me) -> bool {
        !["", me.login.as_str()].contains(&self.of("quien"))
    }
    /// El archivo que se ha quedado a medias se nombra, para decir que no va.
    fn with(mut self, file: Option<String>, size: u64) -> Load {
        if let Some(name) = file {
            self.files.push(Upload {
                name,
                size,
                data: None,
            })
        }
        self
    }
}
