//! The daemon's one HTTP client to a session server's `/gate/v1`. Every
//! exchange runs on a fresh loopback connection that is first challenged for
//! its identity, so the session's secret is only ever sent to a listener that
//! proved it holds it.

use std::fmt;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use crate::gate::proto::{self, IdentityResponse};
use axum::body::{Body, to_bytes};
use futures_util::{SinkExt, StreamExt};
use hmac::{Hmac, KeyInit, Mac};
use hyper::client::conn::http1;
use hyper::header::{
    AUTHORIZATION, CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap, HeaderValue, ORIGIN,
    SEC_WEBSOCKET_PROTOCOL, TRANSFER_ENCODING, UPGRADE,
};
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
pub use tokio_tungstenite::tungstenite::protocol::CloseFrame;
pub use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
pub use tokio_tungstenite::tungstenite::{Error as SocketError, Message};
use tokio_tungstenite::{WebSocketStream, client_async};

/// The subprotocol of the session's console socket.
const SUBPROTOCOL: &str = "hex.console.v1";

/// The route of the session's console socket, below `/gate/v1`.
const SOCKET_PATH: &str = "/gate/v1/c/ws/v1";

/// How long one exchange with a session may take, connection included.
const DEADLINE: Duration = Duration::from_secs(5);

/// The largest answer body the client reads.
const MAX_RESPONSE: usize = 8 * 1024 * 1024;

/// What a session's identity proof is keyed and labelled with.
const PROOF_LABEL: &str = "hex-gate.identity.v1";

/// Why a call to a session server failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientError {
    /// The listener did not prove it holds the session's secret.
    Identity,
    /// Nothing answered on the port, or the connection broke.
    Unreachable,
    /// The session did not answer within the deadline.
    Timeout,
    /// The answer was malformed or larger than the client reads.
    BadResponse,
    /// The path is not a path below `/gate/v1`.
    BadPath,
    /// The system's random source failed.
    Entropy,
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Identity => "the listener did not prove the session's identity",
            Self::Unreachable => "the session server is unreachable",
            Self::Timeout => "the session server did not answer in time",
            Self::BadResponse => "the session server's answer is malformed or too large",
            Self::BadPath => "the path is not a path below /gate/v1",
            Self::Entropy => "no random challenge could be made",
        })
    }
}

impl std::error::Error for ClientError {}

/// What a session server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionResponse {
    /// The HTTP status.
    pub status: u16,
    /// The response headers, as sent.
    pub headers: HeaderMap,
    /// The body bytes, as sent.
    pub body: Vec<u8>,
}

/// A session server on a loopback port, and the secret it must prove it holds.
#[derive(Clone)]
pub struct SessionClient {
    port: u16,
    server_id: Arc<str>,
    epoch: Arc<str>,
    secret: Arc<str>,
}

impl fmt::Debug for SessionClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionClient")
            .field("port", &self.port)
            .field("server_id", &self.server_id)
            .field("secret", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl SessionClient {
    /// Connects to the session `server_id` of `epoch` listening on `port`:
    /// it runs the identity challenge, and only a listener that proves it
    /// holds `gate_secret` yields a client.
    ///
    /// # Errors
    /// [`ClientError::Identity`] when the answer is not the session's proof,
    /// [`ClientError::Unreachable`] or [`ClientError::Timeout`] when it does not
    /// answer.
    pub async fn connect(
        port: u16,
        server_id: &str,
        epoch: &str,
        gate_secret: &str,
    ) -> Result<Self, ClientError> {
        // The secret travels in a header: anything else cannot be sent.
        let sendable = !gate_secret.is_empty() && gate_secret.bytes().all(|b| b.is_ascii_graphic());
        if !sendable {
            return Err(ClientError::Identity);
        }
        let client = Self {
            port,
            server_id: server_id.into(),
            epoch: epoch.into(),
            secret: gate_secret.into(),
        };
        client.challenge().await?;
        Ok(client)
    }

    /// The port of the session this client talks to.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The `server_id` the session registered.
    #[must_use]
    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    /// The epoch the session registered.
    #[must_use]
    pub fn epoch(&self) -> &str {
        &self.epoch
    }

    /// True when `secret` is the one this client presents; compared in
    /// constant time.
    pub(super) fn holds(&self, secret: &str) -> bool {
        self.secret.as_bytes().ct_eq(secret.as_bytes()).into()
    }

    /// `GET`s `path` (below `/gate/v1`) with the session's credential.
    ///
    /// # Errors
    /// [`ClientError`] when the identity challenge fails or the call fails or
    /// times out. A status other than 2xx is an answer, not an error.
    pub async fn get(&self, path: &str) -> Result<SessionResponse, ClientError> {
        self.call(Method::GET, path, Vec::new(), &HeaderMap::new(), DEADLINE)
            .await
    }

    /// `GET`s `path` (below `/gate/v1`, query included) with `headers` and the
    /// session's credential. The challenge and the call together end within
    /// `deadline`. `Host`, `Authorization` and the headers that frame a
    /// message are the client's own and never taken from `headers`.
    ///
    /// # Errors
    /// [`ClientError`] when the identity challenge fails or the call fails or
    /// does not finish within `deadline`. A status other than 2xx is an answer.
    pub async fn get_raw(
        &self,
        path: &str,
        headers: &HeaderMap,
        deadline: Duration,
    ) -> Result<SessionResponse, ClientError> {
        tokio::time::timeout(
            deadline,
            self.call(Method::GET, path, Vec::new(), headers, deadline),
        )
        .await
        .map_err(|_| ClientError::Timeout)?
    }

    /// `POST`s the JSON `body` to `path` (below `/gate/v1`) with the session's
    /// credential.
    ///
    /// # Errors
    /// [`ClientError`] when the identity challenge fails or the call fails or
    /// times out. A status other than 2xx is an answer, not an error.
    pub async fn post(&self, path: &str, body: Vec<u8>) -> Result<SessionResponse, ClientError> {
        self.call(Method::POST, path, body, &HeaderMap::new(), DEADLINE)
            .await
    }

    /// Opens the session's console socket: it runs the identity challenge on
    /// its own connection, then upgrades a new one with `Host` and `Origin`
    /// naming the session's loopback authority, the credential and the
    /// subprotocol `hex.console.v1`.
    ///
    /// # Errors
    /// [`ClientError`] when the challenge fails, nothing answers in time, or
    /// the session answers the upgrade with anything but the subprotocol's
    /// `101`.
    pub async fn open_socket(&self) -> Result<SessionSocket, ClientError> {
        let open = async {
            self.challenge().await?;
            let authority = format!("127.0.0.1:{}", self.port);
            let mut request = format!("ws://{authority}{SOCKET_PATH}")
                .into_client_request()
                .map_err(|_| ClientError::BadPath)?;
            let mut credential = HeaderValue::from_str(&format!("Bearer {}", self.secret))
                .map_err(|_| ClientError::Identity)?;
            credential.set_sensitive(true);
            let origin = HeaderValue::from_str(&format!("http://{authority}"))
                .map_err(|_| ClientError::BadPath)?;
            let headers = request.headers_mut();
            headers.insert(AUTHORIZATION, credential);
            headers.insert(ORIGIN, origin);
            headers.insert(
                SEC_WEBSOCKET_PROTOCOL,
                HeaderValue::from_static(SUBPROTOCOL),
            );
            let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))
                .await
                .map_err(|_| ClientError::Unreachable)?;
            let (socket, answer) =
                client_async(request, stream)
                    .await
                    .map_err(|error| match error {
                        SocketError::Http(_) => ClientError::BadResponse,
                        _ => ClientError::Unreachable,
                    })?;
            let chosen = answer
                .headers()
                .get(SEC_WEBSOCKET_PROTOCOL)
                .and_then(|value| value.to_str().ok());
            if chosen != Some(SUBPROTOCOL) {
                return Err(ClientError::BadResponse);
            }
            Ok(SessionSocket { socket })
        };
        tokio::time::timeout(DEADLINE, open)
            .await
            .map_err(|_| ClientError::Timeout)?
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
        extra: &HeaderMap,
        deadline: Duration,
    ) -> Result<SessionResponse, ClientError> {
        let plain = path.starts_with('/') && path.bytes().all(|b| b.is_ascii_graphic());
        if !plain || path.contains('#') {
            return Err(ClientError::BadPath);
        }
        self.challenge().await?;
        let mut credential = HeaderValue::from_str(&format!("Bearer {}", self.secret))
            .map_err(|_| ClientError::Identity)?;
        credential.set_sensitive(true);
        let mut request = self
            .request(method, &format!("/gate/v1{path}"), body)
            .map_err(|_| ClientError::BadPath)?;
        for (name, value) in extra {
            // A caller header that framed the message or named another
            // host or credential would let the call leave the session it was
            // challenged for.
            let own = [
                HOST,
                AUTHORIZATION,
                CONNECTION,
                CONTENT_LENGTH,
                TRANSFER_ENCODING,
                UPGRADE,
            ];
            if !own.contains(name) {
                request.headers_mut().append(name, value.clone());
            }
        }
        request.headers_mut().insert(AUTHORIZATION, credential);
        exchange(self.port, request, deadline).await
    }

    fn request(
        &self,
        method: Method,
        target: &str,
        body: Vec<u8>,
    ) -> Result<Request<Body>, hyper::http::Error> {
        let mut builder = Request::builder()
            .method(method)
            .uri(target)
            .header(HOST, format!("127.0.0.1:{}", self.port));
        if !body.is_empty() {
            builder = builder.header(CONTENT_TYPE, "application/json");
        }
        builder.body(Body::from(body))
    }

    /// Asks the listener for its proof on a new connection and checks it. No
    /// credential is sent with the challenge.
    async fn challenge(&self) -> Result<(), ClientError> {
        let mut raw = [0_u8; 16];
        getrandom::fill(&mut raw).map_err(|_| ClientError::Entropy)?;
        let challenge = hex_lower(&raw);
        let target = format!("/gate/v1/identity?challenge={challenge}");
        let request = self
            .request(Method::GET, &target, Vec::new())
            .map_err(|_| ClientError::BadPath)?;
        let answer = exchange(self.port, request, DEADLINE).await?;
        let identity: IdentityResponse = proto::from_slice(&answer.body)
            .ok()
            .filter(|_| answer.status == 200)
            .ok_or(ClientError::Identity)?;
        if identity.server_id != *self.server_id || identity.epoch != *self.epoch {
            return Err(ClientError::Identity);
        }
        let proof = unhex(&identity.proof).ok_or(ClientError::Identity)?;
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(self.secret.as_bytes())
            .map_err(|_| ClientError::Identity)?;
        mac.update(
            format!(
                "{PROOF_LABEL}\n{challenge}\n{}\n{}\n{}",
                self.server_id, self.epoch, self.port
            )
            .as_bytes(),
        );
        // `verify_slice` compares in constant time.
        mac.verify_slice(&proof).map_err(|_| ClientError::Identity)
    }
}

/// An open console socket to a session: frames in and out, no traffic rules.
#[derive(Debug)]
pub struct SessionSocket {
    socket: WebSocketStream<TcpStream>,
}

impl SessionSocket {
    /// The next frame; `None` once the session's end is closed. Cancel-safe.
    pub async fn recv(&mut self) -> Option<Result<Message, SocketError>> {
        self.socket.next().await
    }

    /// Sends `frame` to the session.
    ///
    /// # Errors
    /// [`SocketError`] when the socket is closed or the write fails.
    pub async fn send(&mut self, frame: Message) -> Result<(), SocketError> {
        self.socket.send(frame).await
    }

    /// Sends a close frame with `frame` and ends the socket.
    ///
    /// # Errors
    /// [`SocketError`] when the close frame cannot be written.
    pub async fn close(&mut self, frame: Option<CloseFrame>) -> Result<(), SocketError> {
        self.socket.close(frame).await
    }
}

/// Ends the connection driver with the exchange, however the exchange ends.
struct DriverGuard(JoinHandle<()>);

impl Drop for DriverGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// One request on one new connection to `127.0.0.1:<port>`, ended at `deadline`.
async fn exchange(
    port: u16,
    request: Request<Body>,
    deadline: Duration,
) -> Result<SessionResponse, ClientError> {
    let run = async {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|_| ClientError::Unreachable)?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|_| ClientError::Unreachable)?;
        let _driver = DriverGuard(tokio::spawn(async move {
            // The connection ends with the exchange; its error is the
            // sender's error too.
            connection.await.ok();
        }));
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| ClientError::Unreachable)?;
        let (parts, body) = response.into_parts();
        let body = to_bytes(Body::new(body), MAX_RESPONSE)
            .await
            .map_err(|_| ClientError::BadResponse)?;
        Ok(SessionResponse {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body: body.to_vec(),
        })
    };
    tokio::time::timeout(deadline, run)
        .await
        .map_err(|_| ClientError::Timeout)?
}

/// Lower-case hex of `bytes`.
fn hex_lower(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        for nibble in [byte >> 4, byte & 0x0f] {
            text.push(char::from_digit(u32::from(nibble), 16).unwrap_or('0'));
        }
    }
    text
}

/// The bytes of a hex string; `None` for odd length or a non-hex character.
fn unhex(text: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|[high, low]| {
            let high = char::from(*high).to_digit(16)?;
            let low = char::from(*low).to_digit(16)?;
            u8::try_from(high * 16 + low).ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        let bytes = [0x00, 0x0f, 0xa5, 0xff];
        assert_eq!(hex_lower(&bytes), "000fa5ff");
        assert_eq!(unhex("000fa5ff"), Some(bytes.to_vec()));
        assert_eq!(unhex("0"), None);
        assert_eq!(unhex("zz"), None);
    }
}
