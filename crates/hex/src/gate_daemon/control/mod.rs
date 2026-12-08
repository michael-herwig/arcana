//! The control side: how `hex mcp` and the CLI talk to the daemon on
//! loopback, the registry of sessions that registered, and the daemon's one
//! client to a session server's `/gate/v1`.

mod admin;
mod client;
mod routes;
mod table;

use std::fmt;
use std::io;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;

pub use admin::{KeyAdmin, KeyError, KeyReset, TrustStatus};
pub use client::{
    ClientError, CloseCode, CloseFrame, Message, SessionClient, SessionResponse, SessionSocket,
    SocketError,
};
pub use table::{Clock, REGISTRATION_TTL, SessionTable, SystemClock};

use crate::gate_daemon::pair::Pairing;
use crate::gate_daemon::state::{GateState, Registry, SessionRef};

/// How long `GET /control/v1/pair/pending` waits for a browser to type the
/// manual code.
pub const PENDING_HOLD: Duration = Duration::from_secs(25);

/// No session registered: the state before the first registration.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyRegistry;

impl Registry for EmptyRegistry {
    fn session(&self, _server_id: &str) -> Option<SessionRef> {
        None
    }
}

/// Binds the control listener: `127.0.0.1` on a port the system picks, and no
/// other address, so no other machine and no other interface reaches it.
///
/// # Errors
/// The I/O error of the bind.
pub async fn bind() -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await
}

/// True when `given` is the control token `expected`, compared in constant
/// time; an empty token matches nothing.
#[must_use]
pub fn token_matches(expected: &str, given: &str) -> bool {
    !expected.is_empty() && bool::from(expected.as_bytes().ct_eq(given.as_bytes()))
}

/// The control listener's state: the daemon's handles, the registry it
/// writes, the token every route but `hello` needs and the port it serves on.
#[derive(Clone)]
pub struct Control {
    state: Arc<GateState>,
    sessions: Arc<SessionTable>,
    token: Arc<str>,
    port: u16,
    pairing: Option<Arc<Pairing>>,
    keys: Option<Arc<dyn KeyAdmin>>,
    drain: Option<DrainHook>,
    pending_hold: Duration,
}

/// What `POST /control/v1/drain` runs: starts the daemon's drain and returns
/// at once.
pub type DrainHook = Arc<dyn Fn() + Send + Sync>;

impl fmt::Debug for Control {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Control")
            .field("port", &self.port)
            .field("token", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl Control {
    /// Control for the listener on `port`. `sessions` is the table `state`'s
    /// registry reads, so a registration shows in every route that looks a
    /// session up.
    #[must_use]
    pub fn new(state: Arc<GateState>, sessions: Arc<SessionTable>, token: &str, port: u16) -> Self {
        Self {
            state,
            sessions,
            token: token.into(),
            port,
            pairing: None,
            keys: None,
            drain: None,
            pending_hold: PENDING_HOLD,
        }
    }

    /// The pairing module the `pair`, `unpair` and `status` routes drive.
    /// Without it they answer 503.
    #[must_use]
    pub fn with_pairing(mut self, pairing: Arc<Pairing>) -> Self {
        self.pairing = Some(pairing);
        self
    }

    /// The key, trust and audit handle of `key/reset` and `status`. Without
    /// it `key/reset` answers 503 and `status` leaves those fields empty.
    #[must_use]
    pub fn with_keys(mut self, keys: Arc<dyn KeyAdmin>) -> Self {
        self.keys = Some(keys);
        self
    }

    /// The hook `drain` runs. Without it `drain` answers 503.
    #[must_use]
    pub fn with_drain(mut self, hook: DrainHook) -> Self {
        self.drain = Some(hook);
        self
    }

    /// Replaces the [`PENDING_HOLD`] of `pair/pending`.
    #[must_use]
    pub const fn with_pending_hold(mut self, hold: Duration) -> Self {
        self.pending_hold = hold;
        self
    }

    /// The listener's routes. Every request must carry no `Origin` and the
    /// exact `Host` `127.0.0.1:<port>`; every route but `hello` needs
    /// `Authorization: Bearer <token>`.
    pub fn router(&self) -> Router {
        routes::build(self)
    }
}
