//! The socket relay: one browser socket joined to one socket the session
//! serves, with the daemon's own close codes and the input frames turned
//! into signed posts.

use std::sync::Arc;
use std::time::Duration;

use crate::gate::proto::{self, Raw};
use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use axum::http::header::{SEC_WEBSOCKET_PROTOCOL, UPGRADE};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tokio::sync::watch;

use super::http::{Admitted, fail, upstream_failure};
use super::input::Action;
use super::{CLOSE_GRANT_EXPIRED, CLOSE_POLICY, CLOSE_SESSION_GONE, Relay};
use crate::gate_daemon::control::{Message as Upstream, SessionSocket};
use crate::gate_daemon::origin::{Limits, WS_SLOW_CONSUMER};

/// The subprotocol both sockets speak.
const SUBPROTOCOL: &str = "hex.console.v1";

/// The close code of a binary frame from the browser.
const CLOSE_BINARY: u16 = 1003;

/// The close code of a message larger than the socket carries.
const CLOSE_TOO_BIG: u16 = 1009;

/// How long the browser may take to accept one frame.
const SEND_DEADLINE: Duration = Duration::from_secs(10);

/// How long either side may take to accept the closing frame.
const CLOSE_DEADLINE: Duration = Duration::from_secs(2);

/// The frame types of a browser that pass to the session untouched.
const READ_FRAMES: [&str; 3] = ["hello", "subscribe", "unsubscribe"];

/// How a joined pair of sockets ended.
enum End {
    /// The browser is gone; there is nobody to tell.
    Browser,
    /// Close the browser's socket with this code.
    Code(u16),
}

/// What one browser frame is.
#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: String,
}

/// An input frame: an action with the id its ack answers.
#[derive(Deserialize)]
struct Frame {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    data: Raw,
}

pub(super) async fn upgrade(relay: Arc<Relay>, admitted: Admitted, request: Request) -> Response {
    let offered = request
        .headers()
        .get_all(SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(','))
        .any(|token| token.trim() == SUBPROTOCOL);
    if !request.headers().contains_key(UPGRADE) || !offered {
        return fail(
            StatusCode::BAD_REQUEST,
            "invalid_input",
            None,
            "this path is a socket of the console subprotocol",
        );
    }
    let upgrade = match WebSocketUpgrade::from_request(request, &()).await {
        Ok(upgrade) => upgrade,
        Err(rejection) => return rejection.into_response(),
    };
    let up = match admitted.client.open_socket().await {
        Ok(socket) => socket,
        Err(error) => return upstream_failure(error),
    };
    let (seat, told) = relay.seat(&admitted.grant.pairing);
    let limits = Limits::default();
    upgrade
        .protocols([SUBPROTOCOL])
        .max_message_size(limits.ws_client_message_bytes)
        .on_upgrade(move |browser| async move {
            let _seat = seat;
            join(&relay, &admitted, browser, up, told).await;
        })
}

/// Pumps frames between the two sockets until one side ends, then closes
/// both.
async fn join(
    relay: &Relay,
    admitted: &Admitted,
    mut browser: WebSocket,
    mut up: SessionSocket,
    mut told: watch::Receiver<Option<u16>>,
) {
    let end = loop {
        tokio::select! {
            frame = browser.recv() => match frame {
                None | Some(Err(_) | Ok(Message::Close(_))) => break End::Browser,
                Some(Ok(Message::Binary(_))) => break End::Code(CLOSE_BINARY),
                Some(Ok(Message::Text(text))) => {
                    if let Some(end) = from_browser(relay, admitted, text.as_str(), &mut browser, &mut up).await {
                        break end;
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            },
            frame = up.recv() => match frame {
                None | Some(Err(_)) => break End::Code(CLOSE_SESSION_GONE),
                Some(Ok(frame)) => {
                    if let Some(end) = from_session(relay, admitted, frame, &mut browser).await {
                        break end;
                    }
                }
            },
            changed = told.changed() => {
                let code = if changed.is_ok() { *told.borrow() } else { None };
                break End::Code(code.unwrap_or(CLOSE_SESSION_GONE));
            }
        }
    };
    if let End::Code(code) = end {
        let frame = CloseFrame {
            code,
            reason: "".into(),
        };
        // A browser that stopped reading cannot take the closing frame either:
        // waiting the full send deadline again would double the stall.
        tokio::time::timeout(CLOSE_DEADLINE, async {
            if browser.send(Message::Close(Some(frame))).await.is_err() {
                return;
            }
            // Read on to the browser's own close: a socket dropped with frames
            // still unread is reset, and the reset can destroy the close frame
            // before the browser reads it.
            while let Some(Ok(message)) = browser.recv().await {
                if matches!(message, Message::Close(_)) {
                    break;
                }
            }
        })
        .await
        .ok();
    }
    // The session may be gone already, so a close that fails or hangs is no
    // news; the socket drops either way.
    tokio::time::timeout(CLOSE_DEADLINE, up.close(None))
        .await
        .ok();
}

/// Sends `frame` to the browser; false when it could not be delivered.
async fn send(browser: &mut WebSocket, frame: Message) -> bool {
    matches!(
        tokio::time::timeout(SEND_DEADLINE, browser.send(frame)).await,
        Ok(Ok(()))
    )
}

/// A text frame from the browser: the grant is checked first, then a read
/// frame passes verbatim and an input frame becomes a signed post whose ack
/// goes back. Any other text closes the socket with policy.
async fn from_browser(
    relay: &Relay,
    admitted: &Admitted,
    text: &str,
    browser: &mut WebSocket,
    up: &mut SessionSocket,
) -> Option<End> {
    let Some(grant) = relay.grants.grant(&admitted.label, &admitted.cookie) else {
        return Some(End::Code(CLOSE_GRANT_EXPIRED));
    };
    let read = proto::from_slice::<Kind>(text.as_bytes())
        .is_ok_and(|frame| READ_FRAMES.contains(&frame.kind.as_str()));
    if read {
        return up
            .send(Upstream::text(text))
            .await
            .is_err()
            .then_some(End::Code(CLOSE_SESSION_GONE));
    }
    // Anything else must be an input frame: forwarding it would skip the
    // signature, the audit entry and the bucket.
    let Ok(frame) = proto::from_slice::<Frame>(text.as_bytes()) else {
        return Some(End::Code(CLOSE_POLICY));
    };
    // Nothing is signed or logged for a frame over the grant's bucket.
    if !relay.input_limit.take(&admitted.label, &grant.pairing) {
        return Some(End::Code(CLOSE_POLICY));
    }
    let action = Action {
        id: frame.id,
        kind: frame.kind,
        data: frame.data,
    };
    let ack = relay.deliver(&admitted.label, &grant, action).await;
    (!send(browser, Message::Text(ack.into())).await).then_some(End::Browser)
}

/// A frame from the session: the grant is checked first, then text passes
/// verbatim and a close frame becomes the code the browser is told.
async fn from_session(
    relay: &Relay,
    admitted: &Admitted,
    frame: Upstream,
    browser: &mut WebSocket,
) -> Option<End> {
    if let Upstream::Close(close) = frame {
        let code = close.map_or(CLOSE_SESSION_GONE, |close| u16::from(close.code));
        let passes = matches!(code, 1000 | 1001 | 4000..=4099);
        let gone = relay.sessions.state_of(&admitted.label).is_none();
        return Some(End::Code(if passes && !gone {
            code
        } else {
            CLOSE_SESSION_GONE
        }));
    }
    let relayed = match frame {
        Upstream::Text(text) => Message::Text(text.as_str().into()),
        Upstream::Binary(bytes) => Message::Binary(Bytes::copy_from_slice(&bytes)),
        _ => return None,
    };
    if relay
        .grants
        .grant(&admitted.label, &admitted.cookie)
        .is_none()
    {
        return Some(End::Code(CLOSE_GRANT_EXPIRED));
    }
    let size = match &relayed {
        Message::Text(text) => text.as_str().len(),
        Message::Binary(bytes) => bytes.len(),
        _ => 0,
    };
    if size > Limits::default().ws_server_message_bytes {
        return Some(End::Code(CLOSE_TOO_BIG));
    }
    (!send(browser, relayed).await).then_some(End::Code(WS_SLOW_CONSUMER))
}
