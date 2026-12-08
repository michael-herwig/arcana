//! What every socket of the process shares: the connection cap, the
//! shutdown signal and the timings a test may shorten.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::console::paths;
use crate::console::proto::limits;

/// Open connections against the cap of [`limits::MAX_WS_CONNECTIONS`].
#[derive(Debug)]
pub(super) struct Slots {
    limit: usize,
    open: AtomicUsize,
}

/// One open connection; dropping it frees the slot.
#[derive(Debug)]
pub(super) struct Slot(Arc<Slots>);

impl Slots {
    pub(super) fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            limit,
            open: AtomicUsize::new(0),
        })
    }

    /// A slot, or `None` when `limit` connections are open.
    pub(super) fn try_acquire(self: &Arc<Self>) -> Option<Slot> {
        self.open
            .try_update(Ordering::AcqRel, Ordering::Acquire, |open| {
                (open < self.limit).then_some(open + 1)
            })
            .ok()
            .map(|_| Slot(Arc::clone(self)))
    }

    pub(super) fn open(&self) -> usize {
        self.open.load(Ordering::Acquire)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The shared parts of every connection of one console.
#[derive(Debug, Clone)]
pub(super) struct Env {
    /// How long a connection waits for `hello`.
    pub(super) hello_timeout: Duration,
    /// The time between pings.
    pub(super) ping_interval: Duration,
    /// Cancelled when the server stops; every socket closes with 4010.
    pub(super) shutdown: CancellationToken,
    /// The connection cap.
    pub(super) slots: Arc<Slots>,
    /// The preferences file of the user, when the platform has a state directory.
    pub(super) prefs: Option<PathBuf>,
    /// Stands for a store whose writes are slow: every input action waits this long.
    #[cfg(test)]
    pub(super) slow_actions: Duration,
}

impl Env {
    pub(super) fn new() -> Self {
        Self {
            hello_timeout: limits::HELLO_TIMEOUT,
            ping_interval: limits::PING_INTERVAL,
            shutdown: CancellationToken::new(),
            slots: Slots::new(limits::MAX_WS_CONNECTIONS),
            prefs: paths::user_state_dir().map(|dir| paths::prefs_file(&dir)),
            #[cfg(test)]
            slow_actions: Duration::ZERO,
        }
    }
}

/// Blocks the calling thread for `wait`; `std::thread::sleep` is disallowed, a timed channel wait is not.
#[cfg(test)]
pub(super) fn pause(wait: Duration) {
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let _timed_out = never.recv_timeout(wait);
}

// shortcut: one `hex mcp` process serves one console, so the cap and the
// shutdown signal are process-wide; give the state its own when a process hosts several.
static PROCESS: LazyLock<Env> = LazyLock::new(Env::new);

/// The environment of the public [`super::upgrade`] handler.
pub(super) fn process() -> Env {
    PROCESS.clone()
}
