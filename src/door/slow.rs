//! Lo que sube el navegador, con un tope de tamaño y otro de paciencia: quien manda un byte por minuto no
//! ocupa un sitio para siempre. Y lo que se le envía, con la misma paciencia: tampoco quien pide y no recoge.
use super::Failure;
use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use std::{
    fmt,
    future::Future,
    io::{Error, ErrorKind, IoSlice, Result as Io},
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    time::{Instant, Sleep, sleep},
};

const IDLE: Duration = Duration::from_secs(45);

#[derive(Debug)]
struct Large;
impl fmt::Display for Large {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pesa demasiado")
    }
}
impl std::error::Error for Large {}
/// ¿Se cortó porque pesaba demasiado?
pub(super) fn too_large(e: &hyper::Error) -> bool {
    let mut why = std::error::Error::source(e);
    while let Some(e) = why {
        if e.is::<Large>() {
            return true;
        }
        why = e.source()
    }
    false
}
pub(super) struct Upload {
    body: Incoming,
    left: u64,
    clock: Pin<Box<Sleep>>,
}
impl Upload {
    pub fn new(body: Incoming, most: u64) -> Self {
        Self {
            body,
            left: most,
            clock: Box::pin(sleep(IDLE)),
        }
    }
}
impl Body for Upload {
    type Data = Bytes;
    type Error = Failure;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Failure>>> {
        match Pin::new(&mut self.body).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                let size = frame.data_ref().map_or(0, |d| d.len() as u64);
                if size > self.left {
                    return Poll::Ready(Some(Err(Large.into())));
                }
                self.left -= size;
                self.clock.as_mut().reset(Instant::now() + IDLE);
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(other) => Poll::Ready(other.map(|r| r.map_err(Into::into))),
            Poll::Pending => match self.clock.as_mut().poll(cx) {
                Poll::Ready(()) => Poll::Ready(Some(Err("Se ha dejado de recibir".into()))),
                Poll::Pending => Poll::Pending,
            },
        }
    }
    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }
    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}
/// Una conexión que se corta si lo enviado no avanza.
pub(super) struct Pushed<S> {
    inner: S,
    most: Duration,
    clock: Option<Pin<Box<Sleep>>>,
}
impl<S> Pushed<S> {
    pub fn new(inner: S, most: Duration) -> Self {
        Self {
            inner,
            most,
            clock: None,
        }
    }
    /// El reloj corre solo mientras hay algo por recoger.
    fn watch<T>(&mut self, cx: &mut Context<'_>, sent: Poll<Io<T>>) -> Poll<Io<T>> {
        if sent.is_ready() {
            self.clock = None;
            return sent;
        }
        let most = self.most;
        let clock = self.clock.get_or_insert_with(|| Box::pin(sleep(most)));
        match clock.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Err(Error::new(
                ErrorKind::TimedOut,
                "Nadie recoge lo enviado",
            ))),
            Poll::Pending => Poll::Pending,
        }
    }
}
impl<S: AsyncRead + Unpin> AsyncRead for Pushed<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<Io<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<S: AsyncWrite + Unpin> AsyncWrite for Pushed<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<Io<usize>> {
        let sent = Pin::new(&mut self.inner).poll_write(cx, buf);
        self.watch(cx, sent)
    }
    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<Io<usize>> {
        let sent = Pin::new(&mut self.inner).poll_write_vectored(cx, bufs);
        self.watch(cx, sent)
    }
    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Io<()>> {
        let sent = Pin::new(&mut self.inner).poll_flush(cx);
        self.watch(cx, sent)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Io<()>> {
        let sent = Pin::new(&mut self.inner).poll_shutdown(cx);
        self.watch(cx, sent)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    #[tokio::test]
    async fn quien_no_recoge_se_queda_sin_sitio() {
        let (ours, mut theirs) = tokio::io::duplex(1024);
        let mut ours = Pushed::new(ours, Duration::from_millis(120));
        // Mientras recoja, aunque sea despacio, sigue.
        let reader = tokio::spawn(async move {
            let mut some = [0u8; 1024];
            for _ in 0..5 {
                sleep(Duration::from_millis(40)).await;
                theirs.read_exact(&mut some).await.unwrap();
            }
            theirs
        });
        ours.write_all(&[7; 6 * 1024]).await.unwrap();
        let _theirs = reader.await.unwrap();
        // Cuando deja de hacerlo, se corta.
        let e = ours.write_all(&[7; 4096]).await.unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
    }
}
