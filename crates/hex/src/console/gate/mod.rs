//! The session side of the gate daemon: the `/gate/v1` routes the daemon calls,
//! the registration task, the consent receipt and the `gate` object of
//! `/healthz`. T5's HTTP layer mounts [`router`] for every `/gate/v1/*` path.

use std::sync::Arc;

use axum::Router;

use super::ConsoleState;

pub mod consent;
pub mod heads;
pub mod health;
pub mod input;
pub mod latch;
pub mod register;
mod routes;

/// The router of the `/gate/v1` routes. It sees the full request path, so a
/// route is declared with its `/gate/v1/` prefix.
pub fn router(state: Arc<ConsoleState>) -> Router {
    Router::new().fallback(routes::serve).with_state(state)
}
