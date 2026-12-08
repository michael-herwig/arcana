//! The relay: a session's own pages and socket, served on its session origin
//! through the filters of the allowlist, and the input envelopes that leave
//! the browser for the session.

mod http;
mod input;
mod limit;
mod path;
mod socket;

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Router;
use tokio::sync::watch;

use crate::gate_daemon::control::SessionTable;
use crate::gate_daemon::pair::Revoke;
use crate::gate_daemon::router::{not_implemented, stub_routes};
use crate::gate_daemon::state::GateState;

/// How long the session may take to answer a relayed request.
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(10);

/// The close code of a socket that sent input faster than its grant may.
pub const CLOSE_POLICY: u16 = 1008;
/// The close code of a socket whose session is gone.
pub const CLOSE_SESSION_GONE: u16 = 4101;
/// The close code of a socket closed because the daemon is draining.
pub const CLOSE_DRAINING: u16 = 4102;
/// The close code of a socket whose `hex_gs` lapsed.
pub const CLOSE_GRANT_EXPIRED: u16 = 4104;

/// What a live `hex_gs` holds on one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The pairing the cookie belongs to.
    pub pairing: String,
}

/// The overview's store of `hex_gs` values.
pub trait Grants: Send + Sync {
    /// The grant the cookie `value` holds on `server_id`, or `None` when no
    /// live cookie of that session has that value.
    fn grant(&self, server_id: &str, value: &str) -> Option<Grant>;
}

/// What a relay is configured with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// How long the session may take to answer a relayed request.
    pub timeout: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            timeout: RESPONSE_TIMEOUT,
        }
    }
}

/// One open browser socket, as the registry tracks it.
struct Seat {
    pairing: String,
    close: watch::Sender<Option<u16>>,
}

/// The relay of one daemon: the routes of a session host, the sockets they
/// opened, and the way those sockets are closed from outside.
pub struct Relay {
    state: Arc<GateState>,
    sessions: Arc<SessionTable>,
    grants: Arc<dyn Grants>,
    settings: Settings,
    draining: AtomicBool,
    next_seat: AtomicU64,
    seats: Mutex<HashMap<u64, Seat>>,
    input_limit: limit::InputLimit,
}

impl fmt::Debug for Relay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Relay")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl Relay {
    /// A relay over the registry `sessions` that signs and logs through
    /// `state` and asks `grants` who may read.
    #[must_use]
    pub fn new(
        state: Arc<GateState>,
        sessions: Arc<SessionTable>,
        grants: Arc<dyn Grants>,
        settings: Settings,
    ) -> Arc<Self> {
        Arc::new(Self {
            state,
            sessions,
            grants,
            settings,
            draining: AtomicBool::new(false),
            next_seat: AtomicU64::new(0),
            seats: Mutex::new(HashMap::new()),
            input_limit: limit::InputLimit::default(),
        })
    }

    /// The routes of a session host. The session is the one the
    /// [`SessionHost`](crate::gate_daemon::router::SessionHost) extension names.
    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .fallback(http::handle)
            .with_state(Arc::clone(self))
    }

    /// Stops serving: every open socket closes with 4102, and every request
    /// after this answers 503.
    pub fn drain(&self) {
        self.draining.store(true, Ordering::SeqCst);
        self.close_where(|_| true, CLOSE_DRAINING);
    }

    fn is_draining(&self) -> bool {
        self.draining.load(Ordering::SeqCst)
    }

    fn seats(&self) -> MutexGuard<'_, HashMap<u64, Seat>> {
        self.seats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells every socket `which` picks to close with `code`; the first code
    /// a socket is told stands.
    fn close_where(&self, which: impl Fn(&Seat) -> bool, code: u16) {
        for seat in self.seats().values().filter(|seat| which(seat)) {
            seat.close.send_if_modified(|told| {
                let first = told.is_none();
                if first {
                    *told = Some(code);
                }
                first
            });
        }
    }

    /// Lists a socket of `pairing`; it leaves the list when the returned
    /// handle drops.
    fn seat(self: &Arc<Self>, pairing: &str) -> (SeatHandle, watch::Receiver<Option<u16>>) {
        let id = self.next_seat.fetch_add(1, Ordering::Relaxed);
        let (close, told) = watch::channel(None);
        self.seats().insert(
            id,
            Seat {
                pairing: pairing.to_owned(),
                close,
            },
        );
        // A drain that began before the socket was listed still reaches it.
        if self.is_draining() {
            self.close_where(|_| true, CLOSE_DRAINING);
        }
        (
            SeatHandle {
                relay: Arc::clone(self),
                id,
            },
            told,
        )
    }
}

impl Revoke for Relay {
    fn revoke(&self, pairing: &str, close_code: u16) {
        self.close_where(|seat| seat.pairing == pairing, close_code);
    }
}

/// The registry entry of one open socket; dropping it ends the entry.
struct SeatHandle {
    relay: Arc<Relay>,
    id: u64,
}

impl Drop for SeatHandle {
    fn drop(&mut self) {
        self.relay.seats().remove(&self.id);
    }
}

/// Every path of a session host that no other module claims: the relay of
/// the session's read routes and its socket.
pub fn router(state: Arc<GateState>) -> Router {
    stub_routes(state, &[]).fallback(not_implemented)
}
