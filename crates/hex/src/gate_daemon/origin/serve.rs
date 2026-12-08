//! The origin listener's accept loop and the limits of a connection.

use std::future::Future;
use std::io;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tower::ServiceExt;

use super::{Limits, Listeners};

/// How long an accept loop rests after the system refuses an accept (out of
/// descriptors, say), so a persistent refusal does not spin.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Waits until the server is told to stop, or is gone.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    // A closed channel means the server ended: stopping is right then too.
    stop.wait_for(|stopped| *stopped).await.ok();
}

/// Serves `app` on every bound socket until `shutdown` resolves, then drains:
/// idle connections close, requests in flight finish, and what is still
/// connected after `limits.drain_abort` (an upgraded socket) is aborted. At
/// most `limits.max_connections` connections are served at once across both
/// families; one more waits in the kernel's queue for a free slot.
///
/// # Errors
/// An accept loop that panicked.
pub async fn serve(
    listeners: Listeners,
    app: Router,
    limits: Limits,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let slots = Arc::new(Semaphore::new(limits.max_connections));
    let (stop_tx, stop_rx) = watch::channel(false);
    let accepting = tokio::spawn(accept_loop(
        listeners.into_vec(),
        app,
        limits,
        slots,
        stop_rx,
    ));
    shutdown.await;
    stop_tx.send_replace(true);
    accepting.await.map_err(io::Error::other)
}

/// The next connection on any of `listeners`.
async fn accept_any(listeners: &[TcpListener]) -> io::Result<TcpStream> {
    std::future::poll_fn(|cx| {
        for listener in listeners {
            if let Poll::Ready(accepted) = listener.poll_accept(cx) {
                return Poll::Ready(accepted.map(|(stream, _)| stream));
            }
        }
        Poll::Pending
    })
    .await
}

/// One loop for both families: the slot is taken once, then whichever socket
/// has a connection gives it, so two loops cannot each hold a slot while the
/// connection waits on the other family.
async fn accept_loop(
    listeners: Vec<TcpListener>,
    app: Router,
    limits: Limits,
    slots: Arc<Semaphore>,
    mut stop: watch::Receiver<bool>,
) {
    let mut connections = JoinSet::new();
    loop {
        while connections.try_join_next().is_some() {}
        // The slot is taken before the accept, so a full house leaves the
        // newcomer in the kernel's queue instead of accepted and idle.
        let permit = tokio::select! {
            () = stopped(&mut stop) => break,
            permit = Arc::clone(&slots).acquire_owned() => match permit {
                Ok(permit) => permit,
                Err(_) => break,
            },
        };
        let stream = tokio::select! {
            () = stopped(&mut stop) => break,
            accepted = accept_any(&listeners) => match accepted {
                Ok(stream) => stream,
                Err(error) => {
                    tracing::warn!(%error, "the origin listener could not accept");
                    tokio::time::sleep(ACCEPT_BACKOFF).await;
                    continue;
                }
            },
        };
        connections.spawn(connection(
            stream,
            app.clone(),
            limits,
            stop.clone(),
            permit,
        ));
    }
    drain(connections, limits.drain_abort).await;
}

async fn drain(mut connections: JoinSet<()>, grace: Duration) {
    let finished = timeout(grace, async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    if finished.is_err() {
        connections.abort_all();
        while connections.join_next().await.is_some() {}
    }
}

async fn connection(
    stream: TcpStream,
    app: Router,
    limits: Limits,
    mut stop: watch::Receiver<bool>,
    _slot: OwnedSemaphorePermit,
) {
    let service = service_fn(move |request: hyper::Request<Incoming>| {
        let app = app.clone();
        async move { app.oneshot(request.map(Body::new)).await }
    });
    // HTTP/1.1 only: browsers never speak cleartext HTTP/2, and HTTP/1.1 is where the limits apply.
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(limits.header_read_timeout)
        .max_buf_size(limits.max_header_bytes);
    let connection = builder
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    tokio::pin!(connection);
    let result = tokio::select! {
        result = connection.as_mut() => result,
        () = stopped(&mut stop) => {
            connection.as_mut().graceful_shutdown();
            connection.await
        }
    };
    if let Err(error) = result {
        tracing::debug!(%error, "a connection ended with an error");
    }
}
