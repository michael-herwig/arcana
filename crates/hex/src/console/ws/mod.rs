//! The WebSocket endpoint: subprotocol, `hello`, snapshots, live events,
//! client actions with acks, limits and close codes. The wire types are in
//! [`super::proto`].

mod actions;
mod conn;
mod env;
pub(crate) mod receiver;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_actions;

use std::future::{Ready, ready};
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::{State, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use super::ConsoleState;
use super::error::Error;
use super::proto::{SUBPROTOCOL, limits};
use env::Env;

/// The upgrade handler of `/ws/v1`, after the router's credential, `Host`
/// and `Origin` checks. It requires the `hex.console.v1` subprotocol (400
/// `invalid_input` without it), refuses the 17th open socket (503
/// `unavailable`) and serves the socket from `welcome` on.
pub fn upgrade(State(state): State<Arc<ConsoleState>>, ws: WebSocketUpgrade) -> Ready<Response> {
    ready(accept(state, ws, &env::process()))
}

/// [`upgrade`] for a socket the gate relays after its own bearer and `Origin`
/// checks: no cookie is read, reads pass and every input action acks `policy`.
pub fn upgrade_relayed(
    State(state): State<Arc<ConsoleState>>,
    ws: WebSocketUpgrade,
) -> Ready<Response> {
    ready(accept_as(state, ws, &env::process(), true))
}

/// Runs one input action for input that arrived with `credential`: `link`
/// for the session cookie, `paired` for input the gate relayed in a verified
/// envelope. `signed` is refused, because only the consent receipt writes it.
/// Blocking: the stores read and write files.
#[must_use]
pub fn run_as(
    state: &ConsoleState,
    id: &str,
    action: super::proto::ClientAction,
    credential: super::model::Credential,
) -> super::proto::Ack {
    actions::run_as(state, None, id, action, credential)
}

/// Closes every open socket with 4010 and tells the page the session ended.
/// The server calls it once when it stops, and the process must outlive the
/// call: it returns once every socket has sent its close, or after a short bound.
pub async fn shutdown() {
    let env = env::process();
    env.shutdown.cancel();
    let drained = async {
        while env.slots.open() > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    // A socket stuck on a dead peer must not hold the exit past the shutdown deadline;
    // each waits at most `CLOSE_WAIT` for the peer's close, so the bound sits just past it.
    let _bounded =
        tokio::time::timeout(conn::CLOSE_WAIT + Duration::from_millis(200), drained).await;
}

fn failure(error: &Error) -> Response {
    let status = StatusCode::from_u16(error.class.http_status()).unwrap_or(StatusCode::BAD_REQUEST);
    (status, Json(error.to_body())).into_response()
}

fn accept(state: Arc<ConsoleState>, ws: WebSocketUpgrade, env: &Env) -> Response {
    accept_as(state, ws, env, false)
}

fn accept_as(state: Arc<ConsoleState>, ws: WebSocketUpgrade, env: &Env, relayed: bool) -> Response {
    // A frame over the cap is a read error on the socket, which the connection answers with 1009.
    let ws = ws
        .protocols([SUBPROTOCOL])
        .max_message_size(limits::MAX_CLIENT_FRAME_BYTES)
        .max_frame_size(limits::MAX_CLIENT_FRAME_BYTES);
    if ws.selected_protocol().is_none() {
        return failure(&Error::invalid_input(format!(
            "the subprotocol {SUBPROTOCOL} is required"
        )));
    }
    let Some(slot) = env.slots.try_acquire() else {
        return failure(
            &Error::unavailable(format!(
                "at most {} sockets are open",
                limits::MAX_WS_CONNECTIONS
            ))
            .with_hint("Close another console tab, then reload."),
        );
    };
    let env = env.clone();
    ws.on_upgrade(move |socket| conn::serve(socket, state, env, slot, relayed))
}
