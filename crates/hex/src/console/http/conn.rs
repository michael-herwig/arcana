//! The listener: IPv4 loopback only, and a header read time per connection.

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{Instant, Sleep, sleep_until};
use tokio_util::sync::CancellationToken;

use super::{Credentials, router_with};
use crate::console::ConsoleState;

/// How long a connection may take to send its request header (C-3039).
pub(super) const HEADER_READ: Duration = Duration::from_secs(10);

/// The loopback listener of the console.
pub struct Listener {
    inner: TcpListener,
    header_read: Duration,
}

/// Binds `127.0.0.1` on the configured port (0 lets the OS choose) and
/// records the bound port in `state`. A wanted port that cannot be bound gives
/// way to a free one, with a warning. No option binds another address
/// (C-3080).
///
/// # Errors
/// The I/O error when no port can be bound.
pub async fn bind(state: &ConsoleState) -> io::Result<Listener> {
    let wanted = state.config.port;
    let (inner, refused) = match TcpListener::bind((Ipv4Addr::LOCALHOST, wanted)).await {
        Ok(inner) => (inner, None),
        Err(error) if wanted != 0 => (
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?,
            Some(error),
        ),
        Err(error) => return Err(error),
    };
    let port = inner.local_addr()?.port();
    if let Some(error) = refused {
        crate::envelope::warn(&format!(
            "warning: hex console: cannot bind 127.0.0.1:{wanted} ({error}); using 127.0.0.1:{port}"
        ));
    }
    state.set_port(port);
    Ok(Listener {
        inner,
        header_read: HEADER_READ,
    })
}

impl Listener {
    /// The address the listener is bound to.
    ///
    /// # Errors
    /// The I/O error of the socket.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner.local_addr()
    }

    #[cfg(test)]
    pub(super) const fn with_header_read(mut self, header_read: Duration) -> Self {
        self.header_read = header_read;
        self
    }
}

impl axum::serve::Listener for Listener {
    type Io = Guarded;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let (stream, addr) = axum::serve::Listener::accept(&mut self.inner).await;
        (Guarded::new(stream, self.header_read), addr)
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.inner.local_addr()
    }
}

/// Serves the console on `listener` with `credentials` until `cancel` fires.
/// Dropping the serve future stops the accept loop; open connections end with the runtime.
///
/// # Errors
/// The I/O error that ended the accept loop.
pub async fn serve(
    listener: Listener,
    state: Arc<ConsoleState>,
    credentials: Arc<Credentials>,
    cancel: CancellationToken,
) -> io::Result<()> {
    tokio::select! {
        served = axum::serve(listener, router_with(state, credentials)) => served,
        () = cancel.cancelled() => Ok(()),
    }
}

/// A connection that must finish its first request header within the header
/// read time, else a read fails and the connection closes. Responses carry
/// `Connection: close`, so the first request is the only one.
pub struct Guarded {
    stream: TcpStream,
    head: Option<Head>,
}

struct Head {
    deadline: Pin<Box<Sleep>>,
    tail: Vec<u8>,
}

impl Guarded {
    fn new(stream: TcpStream, header_read: Duration) -> Self {
        Self {
            stream,
            head: Some(Head {
                deadline: Box::pin(sleep_until(Instant::now() + header_read)),
                tail: Vec::new(),
            }),
        }
    }
}

impl Head {
    /// Whether `fresh`, read after the bytes of earlier reads, completes the header.
    fn finishes(&mut self, fresh: &[u8]) -> bool {
        let mut window = std::mem::take(&mut self.tail);
        window.extend_from_slice(fresh);
        let done = window.windows(4).any(|quad| quad == b"\r\n\r\n")
            || window.windows(2).any(|pair| pair == b"\n\n");
        self.tail = window.split_at(window.len().saturating_sub(3)).1.to_vec();
        done
    }
}

impl AsyncRead for Guarded {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        if let Some(head) = this.head.as_mut()
            && head.deadline.as_mut().poll(cx).is_ready()
        {
            return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
        }
        let before = buf.filled().len();
        let polled = Pin::new(&mut this.stream).poll_read(cx, buf);
        if let (Poll::Ready(Ok(())), Some(head)) = (&polled, this.head.as_mut())
            && head.finishes(buf.filled().split_at(before).1)
        {
            this.head = None;
        }
        polled
    }
}

impl AsyncWrite for Guarded {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}
