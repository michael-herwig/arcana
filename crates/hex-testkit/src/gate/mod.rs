//! Test kit for the gate daemon and the session servers it signs for: an
//! isolated state environment, a signer that forges envelopes, trust files
//! and audit chains, and fakes for the two sides of the control wire.
//!
//! The kit never depends on `hex`: it writes the wire by hand,
//! so a test that parses its output through the real types checks both sides.
//! The signer lives here only; a release `hex` links verification alone.

mod env;
mod fakes;
mod forger;

use std::fmt;

pub use env::GateEnv;
pub use fakes::{
    FakeDaemon, FakeSession, MemoryPairings, Recorded, Reply, ScriptedRegistry, SessionSpec,
    SocketSet,
};
pub use forger::{
    AuditChain, ConsentSpec, EnvelopeParts, Forger, InputSpec, TYPE_CONSENT, TYPE_HELLO,
    TYPE_INPUT, TYPE_TRUST, now_secs, pae, sha256_hex,
};

/// Why a kit helper could not do what it was asked.
#[derive(Debug)]
pub enum GateKitError {
    /// A file, directory or socket operation failed.
    Io(std::io::Error),
    /// A body did not serialise or a file did not parse.
    Json(serde_json::Error),
    /// A request or file was not shaped as the helper needs; the text says how.
    Shape(String),
}

impl fmt::Display for GateKitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "gate kit i/o: {error}"),
            Self::Json(error) => write!(f, "gate kit json: {error}"),
            Self::Shape(what) => write!(f, "gate kit: {what}"),
        }
    }
}

impl std::error::Error for GateKitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Shape(_) => None,
        }
    }
}

impl From<std::io::Error> for GateKitError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for GateKitError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
