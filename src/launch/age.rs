//! El formato de las copias: el de age (https://age-encryption.org/v1), con contraseña. Es público y hay
//! programas que lo abren en cualquier sistema: `age -d copia.tar.gz.age | tar xz`. Una copia de seguridad
//! no puede depender de que este programa siga existiendo.
use crate::{Res, err};
use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD as B64};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce, aead::Aead};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::io::{BufRead, Read, Write};

const INTRO: &str = "age-encryption.org/v1";
/// Lo que se cifra de cada vez, y lo que ocupa ya cifrado.
const CHUNK: usize = 64 * 1024;
const SEALED: usize = CHUNK + 16;
/// Cuesta poco abrirla a propósito: la clave la inventa el programa, con 150 bits, y no hay nada que probar.
const WORK: u8 = 12;
/// La que hace el programa oficial gasta 18; más de 22 podría dejar sin memoria al servidor.
const WORK_MAX: u8 = 22;

fn random<const N: usize>() -> Res<[u8; N]> {
    let mut buf = [0; N];
    getrandom::getrandom(&mut buf).map_err(err)?;
    Ok(buf)
}
/// La clave que envuelve a la del archivo.
fn wrap(pass: &str, salt: &[u8], work: u8) -> Res<ChaCha20Poly1305> {
    let salt = [b"age-encryption.org/v1/scrypt", salt].concat();
    let params = scrypt::Params::new(work, 8, 1, 32).map_err(err)?;
    let mut key = [0; 32];
    scrypt::scrypt(pass.as_bytes(), &salt, &params, &mut key).map_err(err)?;
    Ok(ChaCha20Poly1305::new(&key.into()))
}
fn derive(file: &[u8], salt: &[u8], what: &str) -> [u8; 32] {
    let mut key = [0; 32];
    // Solo falla si se piden más de 8 kB.
    let _ = Hkdf::<Sha256>::new(Some(salt), file).expand(what.as_bytes(), &mut key);
    key
}
fn seal_of(file: &[u8], header: &str) -> Res<Hmac<Sha256>> {
    let key = derive(file, &[], "header");
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&key).map_err(err)?;
    mac.update(header.as_bytes());
    Ok(mac)
}
/// El contador de cada trozo. El último lleva una marca: si falta, el archivo está cortado.
fn nonce(n: u64, last: bool) -> [u8; 12] {
    let mut out = [0; 12];
    out[3..11].copy_from_slice(&n.to_be_bytes());
    out[11] = last as u8;
    out
}

/// Cifra lo que se le escribe. Sin `finish` no hay copia.
pub(crate) struct Sealer<W: Write> {
    out: W,
    cipher: ChaCha20Poly1305,
    buf: Vec<u8>,
    n: u64,
}
impl<W: Write> Sealer<W> {
    pub fn new(mut out: W, pass: &str) -> Res<Self> {
        let (file, salt) = (random::<16>()?, random::<16>()?);
        let body = (wrap(pass, &salt, WORK)?)
            .encrypt(&Nonce::default(), file.as_slice())
            .map_err(err)?;
        let header = format!(
            "{INTRO}\n-> scrypt {} {WORK}\n{}\n---",
            B64.encode(salt),
            B64.encode(body)
        );
        let mac = seal_of(&file, &header)?.finalize().into_bytes();
        let salt = random::<16>()?;
        writeln!(out, "{header} {}", B64.encode(mac))
            .and_then(|_| out.write_all(&salt))
            .map_err(err)?;
        Ok(Self {
            out,
            cipher: ChaCha20Poly1305::new(&derive(&file, &salt, "payload").into()),
            buf: Vec::with_capacity(CHUNK),
            n: 0,
        })
    }
    fn flush_chunk(&mut self, last: bool) -> std::io::Result<()> {
        let sealed = (self.cipher)
            .encrypt(&nonce(self.n, last).into(), self.buf.as_slice())
            .map_err(|_| std::io::Error::other("No se ha podido cifrar"))?;
        self.buf.clear();
        self.n += 1;
        self.out.write_all(&sealed)
    }
    pub fn finish(mut self) -> std::io::Result<W> {
        self.flush_chunk(true)?;
        self.out.flush()?;
        Ok(self.out)
    }
}
impl<W: Write> Write for Sealer<W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        // El trozo lleno espera a saber si detrás viene algo: el último se marca.
        if self.buf.len() == CHUNK && !data.is_empty() {
            self.flush_chunk(false)?
        }
        let n = data.len().min(CHUNK - self.buf.len());
        self.buf.extend_from_slice(&data[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Descifra al leer. Cada trozo se comprueba antes de darlo.
pub(crate) struct Opener<R: Read> {
    input: R,
    cipher: ChaCha20Poly1305,
    /// El trozo cifrado siguiente, ya leído: hace falta para saber si el actual es el último.
    ahead: Vec<u8>,
    plain: Vec<u8>,
    at: usize,
    n: u64,
    done: bool,
}
/// Por qué no se abre una copia.
pub(crate) const WRONG: &str = "La clave no es la de esta copia";
impl<R: BufRead> Opener<R> {
    pub fn new(mut input: R, pass: &str) -> Res<Self> {
        let not = || "Ese archivo no es una copia de PulsePyme".to_owned();
        let mut line = || -> Res<String> {
            let mut raw = vec![];
            (&mut input)
                .take(256)
                .read_until(b'\n', &mut raw)
                .map_err(err)?;
            if raw.pop() != Some(b'\n') {
                return Err(not());
            }
            String::from_utf8(raw).map_err(|_| not())
        };
        if line()? != INTRO {
            return Err(not());
        }
        let (stanza, body, end) = (line()?, line()?, line()?);
        let parts: Vec<&str> = stanza.split(' ').collect();
        let ["->", "scrypt", salt, work] = parts[..] else {
            return Err("Esa copia no se abre con una clave: se cifró de otra manera".into());
        };
        let work: u8 = work.parse().map_err(|_| not())?;
        if !(1..=WORK_MAX).contains(&work) {
            return Err(not());
        }
        let salt = B64.decode(salt).map_err(|_| not())?;
        let sealed = B64.decode(&body).map_err(|_| not())?;
        let file = (wrap(pass, &salt, work)?)
            .decrypt(&Nonce::default(), sealed.as_slice())
            .map_err(|_| WRONG)?;
        let mac = end.strip_prefix("--- ").ok_or_else(not)?;
        let mac = B64.decode(mac).map_err(|_| not())?;
        let header = format!("{INTRO}\n{stanza}\n{body}\n---");
        let altered = |_| "La copia está alterada".to_owned();
        seal_of(&file, &header)?
            .verify_slice(&mac)
            .map_err(altered)?;
        let mut salt = [0; 16];
        input.read_exact(&mut salt).map_err(|_| not())?;
        let mut ahead = vec![];
        (&mut input)
            .take(SEALED as u64)
            .read_to_end(&mut ahead)
            .map_err(err)?;
        Ok(Self {
            input,
            cipher: ChaCha20Poly1305::new(&derive(&file, &salt, "payload").into()),
            ahead,
            plain: vec![],
            at: 0,
            n: 0,
            done: false,
        })
    }
}
impl<R: Read> Read for Opener<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        while self.at == self.plain.len() {
            if self.done {
                return Ok(0);
            }
            let chunk = std::mem::take(&mut self.ahead);
            (&mut self.input)
                .take(SEALED as u64)
                .read_to_end(&mut self.ahead)?;
            self.done = self.ahead.is_empty();
            self.plain = (self.cipher)
                .decrypt(&nonce(self.n, self.done).into(), chunk.as_slice())
                .map_err(|_| std::io::Error::other("La copia está cortada o alterada"))?;
            self.at = 0;
            self.n += 1;
        }
        let n = out.len().min(self.plain.len() - self.at);
        out[..n].copy_from_slice(&self.plain[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PASS: &str = "7K2MQ-0A1B2-C3D4E-F5G6H-J7K8M-N9P0Q";
    fn sealed(data: &[u8]) -> Vec<u8> {
        let mut s = Sealer::new(vec![], PASS).unwrap();
        s.write_all(data).unwrap();
        s.finish().unwrap()
    }
    fn open(bytes: &[u8], pass: &str) -> Res<Vec<u8>> {
        let mut out = vec![];
        (Opener::new(bytes, pass)?)
            .read_to_end(&mut out)
            .map_err(err)?;
        Ok(out)
    }
    #[test]
    fn what_goes_in_comes_out() {
        for n in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK] {
            let data: Vec<u8> = (0..n).map(|i| (i * 7 % 251) as u8).collect();
            assert_eq!(open(&sealed(&data), PASS).unwrap(), data, "{n}");
        }
    }
    #[test]
    fn a_damaged_copy_is_never_taken_for_good() {
        let good = sealed(&vec![3; 2 * CHUNK + 5]);
        assert_eq!(open(&good, "otra").unwrap_err(), WRONG);
        for cut in [
            good.len() - 1,
            good.len() - 21,
            good.len() - 21 - SEALED,
            40,
            0,
        ] {
            assert!(open(&good[..cut], PASS).is_err(), "{cut}");
        }
        for at in [30, 120, 200, good.len() - 30] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(open(&bad, PASS).is_err(), "{at}");
        }
        let mut long = good.clone();
        long.push(0);
        assert!(open(&long, PASS).is_err());
    }
}
