//! The self-probe: the daemon asks its own port, by each bound family, who
//! answers. Only this process can compute the answer, so another process on
//! the port is told apart from the daemon.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::OnceLock;
use std::time::Duration;

use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use super::shell::error_response;

/// How often a running daemon probes its own port.
pub const PROBE_INTERVAL: Duration = Duration::from_secs(60);

/// The path the probe asks.
pub(super) const PROBE_PATH: &str = "/_gate/probe";

/// The longest a probe waits to connect, and then to read the answer.
const STEP: Duration = Duration::from_secs(5);

/// The most reply bytes a probe reads.
const MAX_REPLY: u64 = 8 * 1024;

/// The longest nonce the route accepts.
const MAX_NONCE: usize = 128;

/// What one probe of the bound addresses found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeVerdict {
    /// Every address answered with this daemon's own value.
    Ours,
    /// Something else answered on `addr`.
    Squatted {
        /// The address that answered wrongly.
        addr: SocketAddr,
    },
    /// Nothing answered on `addr` in time.
    Unreachable {
        /// The address that did not answer.
        addr: SocketAddr,
    },
}

impl ProbeVerdict {
    /// The drain reason this verdict calls for, if any. A silent address is
    /// not proof of a squatter, so only a wrong answer drains.
    #[must_use]
    pub fn drain_reason(&self) -> Option<&'static str> {
        match self {
            Self::Squatted { .. } => Some("port_squatted"),
            Self::Ours | Self::Unreachable { .. } => None,
        }
    }
}

/// The per-start secret; `None` when the system has no randomness.
fn secret() -> Option<&'static [u8; 32]> {
    static START: OnceLock<Option<[u8; 32]>> = OnceLock::new();
    START
        .get_or_init(|| {
            let mut bytes = [0_u8; 32];
            getrandom::fill(&mut bytes).ok().map(|()| bytes)
        })
        .as_ref()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        // Writing to a String cannot fail.
        write!(out, "{byte:02x}").ok();
        out
    })
}

/// What the daemon answers to the nonce `n`.
fn answer(n: &str) -> Option<String> {
    let secret = secret()?;
    let digest = Sha256::new()
        .chain_update(b"hex-gate.probe.v1\0")
        .chain_update(secret)
        .chain_update(n.as_bytes())
        .finalize();
    Some(hex(&digest))
}

#[derive(Deserialize)]
pub(super) struct ProbeQuery {
    n: Option<String>,
}

/// `GET /_gate/probe?n=<nonce>`: the daemon's answer to that nonce.
pub(super) async fn route(Query(query): Query<ProbeQuery>) -> Response {
    let Some(n) = query.n.filter(|n| {
        !n.is_empty() && n.len() <= MAX_NONCE && n.bytes().all(|b| b.is_ascii_alphanumeric())
    }) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_input",
            "the probe needs a nonce `n`",
        );
    };
    match answer(&n) {
        Some(body) => ([("content-type", "text/plain")], body).into_response(),
        None => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            "no randomness",
        ),
    }
}

enum Asked {
    Ours,
    Foreign,
    Silent,
}

async fn ask(addr: SocketAddr, host: &str) -> Asked {
    let mut raw = [0_u8; 16];
    if getrandom::fill(&mut raw).is_err() {
        return Asked::Silent;
    }
    let n = hex(&raw);
    let Some(expected) = answer(&n) else {
        return Asked::Silent;
    };
    let Ok(Ok(mut stream)) = timeout(STEP, TcpStream::connect(addr)).await else {
        return Asked::Silent;
    };
    let request =
        format!("GET {PROBE_PATH}?n={n} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).await.is_err() {
        return Asked::Foreign;
    }
    let mut reply = Vec::new();
    // A reset after some bytes still leaves the bytes to judge.
    let read = timeout(STEP, stream.take(MAX_REPLY).read_to_end(&mut reply)).await;
    if read.is_err() && reply.is_empty() {
        return Asked::Silent;
    }
    let text = String::from_utf8_lossy(&reply);
    let ours = text.starts_with("HTTP/1.1 200")
        && text
            .split_once("\r\n\r\n")
            .is_some_and(|(_, body)| body.trim() == expected);
    if ours { Asked::Ours } else { Asked::Foreign }
}

/// Asks `GET /_gate/probe?n=<fresh nonce>` of every address, with `host` as
/// the `Host`. A wrong answer anywhere is [`ProbeVerdict::Squatted`] and
/// outranks an address that did not answer.
pub async fn self_probe(addrs: &[SocketAddr], host: &str) -> ProbeVerdict {
    let mut silent = None;
    for &addr in addrs {
        match ask(addr, host).await {
            Asked::Ours => {}
            Asked::Foreign => return ProbeVerdict::Squatted { addr },
            Asked::Silent => silent = silent.or(Some(addr)),
        }
    }
    silent.map_or(ProbeVerdict::Ours, |addr| ProbeVerdict::Unreachable {
        addr,
    })
}
