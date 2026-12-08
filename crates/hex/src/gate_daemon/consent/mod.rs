//! The consent click: the confirm view, the checks of the click and the
//! signed delivery to the session that asked.
//!
//! The view re-fetches the record through the daemon's client to the session
//! and renders only what that client returned. The click checks, in order,
//! the device proof, the display nonce, the re-fetched subject and the
//! option, then signs a body built from the session's own bytes under the
//! log's lock and delivers it. No route signs bytes the browser supplied.

mod click;
mod nonces;
mod reply;
mod subject;
mod view;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post};

use crate::gate_daemon::audit::Log;
use crate::gate_daemon::control::{Clock, SessionTable};
use crate::gate_daemon::overview::Browsers;
use crate::gate_daemon::router::stub_routes;
use crate::gate_daemon::state::GateState;

use nonces::Nonces;

const MAX_BODY: usize = 16 * 1024;

/// The consent module of one daemon.
pub struct Consent {
    state: Arc<GateState>,
    browsers: Arc<dyn Browsers>,
    sessions: Arc<SessionTable>,
    log: Arc<Log>,
    clock: Arc<dyn Clock>,
    nonces: Mutex<Nonces>,
}

impl std::fmt::Debug for Consent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Consent").finish_non_exhaustive()
    }
}

impl Consent {
    /// The consent module over the registered `sessions` and the paired
    /// `browsers`. It signs and logs through `log`, and reads the arm and the
    /// life of a display nonce from `clock`.
    #[must_use]
    pub fn new(
        state: Arc<GateState>,
        browsers: Arc<dyn Browsers>,
        sessions: Arc<SessionTable>,
        log: Arc<Log>,
        clock: Arc<dyn Clock>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state,
            browsers,
            sessions,
            log,
            clock,
            nonces: Mutex::new(Nonces::default()),
        })
    }

    fn nonces(&self) -> MutexGuard<'_, Nonces> {
        // A panic under the lock leaves the map as the last complete call did.
        self.nonces.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// True when `headers` name a host the gate serves its own pages on.
    fn on_gate(&self, headers: &axum::http::HeaderMap) -> bool {
        headers
            .get(axum::http::header::HOST)
            .and_then(|host| host.to_str().ok())
            .is_some_and(|host| {
                matches!(
                    self.state.hosts.classify(host),
                    crate::gate_daemon::state::HostKind::Gate
                        | crate::gate_daemon::state::HostKind::Localhost
                        | crate::gate_daemon::state::HostKind::Allowed
                )
            })
    }

    /// The routes of the gate hosts: the confirm view and the click.
    pub fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route("/confirm/{sid}/{decision}", get(view::confirm))
            .route("/api/v1/consent", post(click::consent))
            .layer(DefaultBodyLimit::max(MAX_BODY))
            .with_state(Arc::clone(self))
    }
}

/// The routes before a [`Consent`] is wired in: both answer 501.
pub fn router(state: Arc<GateState>) -> Router {
    stub_routes(state, &["/confirm/{sid}/{decision}", "/api/v1/consent"])
}
