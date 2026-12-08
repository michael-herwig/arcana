//! The overview: the human's list of sessions and open decisions, and the
//! single-use tickets that carry the browser into a session origin.
//!
//! A paired browser's `GET /` shows every registered session with its open
//! decisions, and the stream keeps the list current. "Open" runs a device
//! proof of purpose `enter` and gets a ticket, good once for 30 s, which the
//! session host turns into its own `hex_gs` cookie. That cookie is the
//! relay's credential: [`Grants`] says which pairing a value belongs to, and
//! it dies with that pairing.

mod listing;
mod routes;
mod store;
mod stream;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::http::HeaderMap;

use crate::gate_daemon::control::{Clock, SessionTable, SystemClock};
use crate::gate_daemon::pair::{ProofError, Revoke};
pub use crate::gate_daemon::relay::{Grant, Grants};
use crate::gate_daemon::state::GateState;

use store::Store;
use stream::Hub;

/// The paired browsers as the overview asks about them.
pub trait Browsers: Send + Sync {
    /// The pairing the request's gate cookie names, if it names a live one.
    fn authenticate(&self, headers: &HeaderMap) -> Option<String>;

    /// The gate cookie value that authenticated the request, which a page
    /// answer sends back so the cookie keeps its 30 days. `None` for a
    /// module that does not set one.
    fn cookie(&self, _headers: &HeaderMap) -> Option<String> {
        None
    }

    /// Verifies a device proof of `pairing`, consuming its challenge.
    ///
    /// # Errors
    /// [`ProofError`] when the challenge, the purpose, the pairing or the
    /// signature is not good.
    fn verify_proof(
        &self,
        pairing: &str,
        purpose: &str,
        binding: &str,
        nonce: &str,
        signature: &str,
    ) -> Result<(), ProofError>;
}

/// No browser is paired: the state before the pairing module is wired in.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBrowsers;

impl Browsers for NoBrowsers {
    fn authenticate(&self, _headers: &HeaderMap) -> Option<String> {
        None
    }

    fn verify_proof(
        &self,
        _pairing: &str,
        _purpose: &str,
        _binding: &str,
        _nonce: &str,
        _signature: &str,
    ) -> Result<(), ProofError> {
        Err(ProofError::Pairing)
    }
}

/// What the overview reads from its surroundings.
#[derive(Clone)]
pub struct Settings {
    /// The clock of tickets and grants.
    pub clock: Arc<dyn Clock>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            clock: Arc::new(SystemClock),
        }
    }
}

/// The overview module of one daemon.
pub struct Overview {
    state: Arc<GateState>,
    sessions: Arc<SessionTable>,
    browsers: Arc<dyn Browsers>,
    clock: Arc<dyn Clock>,
    store: Mutex<Store>,
    hub: Arc<Hub>,
}

impl Overview {
    /// The overview over `sessions` and the paired `browsers`.
    #[must_use]
    pub fn new(
        state: Arc<GateState>,
        sessions: Arc<SessionTable>,
        browsers: Arc<dyn Browsers>,
        settings: Settings,
    ) -> Arc<Self> {
        let overview = Arc::new(Self {
            state,
            sessions,
            browsers,
            clock: settings.clock,
            store: Mutex::new(Store::default()),
            hub: Arc::new(Hub::new()),
        });
        overview.changed();
        overview
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The routes of the gate hosts.
    pub fn router(self: &Arc<Self>) -> Router {
        routes::gate(Arc::clone(self))
    }

    /// The one route of a session host: a ticket becomes its own cookie.
    pub fn enter_router(self: &Arc<Self>) -> Router {
        routes::session(Arc::clone(self))
    }

    /// Reads the sessions again and sends the stream's sockets the new list
    /// if it differs from the last one. The daemon calls it after each poll.
    pub fn changed(&self) {
        self.hub
            .publish(listing::frame(&listing::sessions(&self.sessions)));
    }
}

impl Grants for Overview {
    fn grant(&self, server_id: &str, value: &str) -> Option<Grant> {
        let now = self.clock.now();
        self.store()
            .grant(&server_id.to_ascii_lowercase(), value, now)
            .map(|pairing| Grant { pairing })
    }
}

impl Revoke for Overview {
    fn revoke(&self, pairing: &str, close_code: u16) {
        self.store().forget(pairing);
        self.hub.close(pairing, close_code);
    }
}

fn unwired(state: Arc<GateState>) -> Arc<Overview> {
    Overview::new(
        state,
        Arc::new(SessionTable::new(Arc::new(SystemClock))),
        Arc::new(NoBrowsers),
        Settings::default(),
    )
}

/// The overview's routes over a state with no sessions and no paired browser:
/// every route refuses. A daemon mounts [`Overview::router`] instead.
pub fn router(state: Arc<GateState>) -> Router {
    unwired(state).router()
}

/// The session host's route over the same unwired state.
pub fn enter_router(state: Arc<GateState>) -> Router {
    unwired(state).enter_router()
}
