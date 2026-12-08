//! The overview stream: each paired browser's socket gets the current list
//! when it opens and the new list whenever it changes. A socket that reads
//! slowly skips the frames in between, so nothing queues behind it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use tokio::sync::{oneshot, watch};

/// How long a frame may take to leave before the socket is dropped.
const SEND_DEADLINE: Duration = Duration::from_secs(5);

struct Open {
    id: u64,
    pairing: String,
    close: oneshot::Sender<u16>,
}

/// The sockets that are open and the list they are shown.
pub(super) struct Hub {
    frame: watch::Sender<String>,
    open: Mutex<Vec<Open>>,
    next: AtomicU64,
}

/// One socket's side of the hub.
pub(super) struct Subscription {
    id: u64,
    changes: watch::Receiver<String>,
    close: oneshot::Receiver<u16>,
}

impl Hub {
    pub(super) fn new() -> Self {
        Self {
            frame: watch::channel(String::new()).0,
            open: Mutex::new(Vec::new()),
            next: AtomicU64::new(0),
        }
    }

    fn open(&self) -> MutexGuard<'_, Vec<Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shows `frame` to every socket, unless it is what they were shown last.
    pub(super) fn publish(&self, frame: String) {
        self.frame.send_if_modified(|shown| {
            if *shown == frame {
                return false;
            }
            *shown = frame;
            true
        });
    }

    /// A socket of `pairing`.
    pub(super) fn subscribe(&self, pairing: &str) -> Subscription {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (close, closed) = oneshot::channel();
        self.open().push(Open {
            id,
            pairing: pairing.to_owned(),
            close,
        });
        Subscription {
            id,
            changes: self.frame.subscribe(),
            close: closed,
        }
    }

    /// Closes every socket of `pairing` with `code`.
    pub(super) fn close(&self, pairing: &str, code: u16) {
        let doomed = {
            let mut open = self.open();
            let (doomed, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut *open)
                .into_iter()
                .partition(|socket| socket.pairing == pairing);
            *open = kept;
            doomed
        };
        for socket in doomed {
            // A socket that already ended has nobody to tell.
            let _ = socket.close.send(code);
        }
    }

    fn release(&self, id: u64) {
        self.open().retain(|socket| socket.id != id);
    }
}

async fn send(socket: &mut WebSocket, message: Message) -> bool {
    tokio::time::timeout(SEND_DEADLINE, socket.send(message))
        .await
        .is_ok_and(|sent| sent.is_ok())
}

/// Serves one socket until it closes, the pairing ends or the list stops.
pub(super) async fn run(hub: Arc<Hub>, subscription: Subscription, mut socket: WebSocket) {
    let Subscription {
        id,
        mut changes,
        mut close,
    } = subscription;
    let first = changes.borrow_and_update().clone();
    let mut alive = send(&mut socket, Message::Text(first.into())).await;
    while alive {
        tokio::select! {
            changed = changes.changed() => {
                alive = changed.is_ok() && {
                    let frame = changes.borrow_and_update().clone();
                    send(&mut socket, Message::Text(frame.into())).await
                };
            }
            code = &mut close => {
                if let Ok(code) = code {
                    let frame = CloseFrame { code, reason: "".into() };
                    send(&mut socket, Message::Close(Some(frame))).await;
                }
                alive = false;
            }
            incoming = socket.recv() => {
                alive = matches!(incoming, Some(Ok(message)) if !matches!(message, Message::Close(_)));
            }
        }
    }
    hub.release(id);
}
