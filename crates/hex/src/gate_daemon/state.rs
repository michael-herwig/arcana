//! What every request handler shares. Each handle sits behind a trait, so a
//! test builds the state from fakes and a module router runs with no daemon,
//! no key and no session behind it.

use std::fmt;
use std::sync::Arc;

use serde_json::Value;

use crate::gate_daemon::{audit, control, origin, pair, sign};

/// A handle failed; the text is for the log and the caller's error object,
/// never for a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleError(pub String);

impl fmt::Display for HandleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HandleError {}

/// A registered session as the daemon addresses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRef {
    /// The session server's id, the label of its origin.
    pub server_id: String,
    /// The loopback port its `/gate/v1` listens on.
    pub port: u16,
}

/// The sessions that registered with the daemon.
pub trait Registry: Send + Sync {
    /// The live session registered as `server_id`.
    fn session(&self, server_id: &str) -> Option<SessionRef>;
}

/// The browsers paired with the daemon.
pub trait Pairings: Send + Sync {
    /// True when at least one pairing is live.
    fn paired(&self) -> bool;
}

/// The daemon's signing key.
pub trait Signer: Send + Sync {
    /// The active key's id; `None` while the key is missing.
    fn kid(&self) -> Option<String>;

    /// Signs `body` as an envelope of `payload_type`; only the four payload
    /// types of the envelope wire are signed.
    ///
    /// # Errors
    /// [`HandleError`] when the key is missing or the type is not signable.
    fn sign(&self, payload_type: &str, body: &[u8]) -> Result<Vec<u8>, HandleError>;
}

/// Where an audit entry landed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    /// The entry's position in the chain.
    pub seq: u64,
    /// The hash of the entry, the chain's head.
    pub head: String,
}

/// The append side of the audit log.
pub trait AuditLog: Send + Sync {
    /// Appends one entry and returns its position.
    ///
    /// # Errors
    /// [`HandleError`] when the line cannot be written and synced.
    fn append(&self, event: &str, fields: Value) -> Result<Receipt, HandleError>;
}

/// How the human chose the gate's host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostMode {
    /// `hex-gate.localhost`, with `localhost` where a browser needs it.
    Auto,
    /// `localhost` only.
    Localhost,
}

/// `gate.toml` as the daemon reads it.
pub trait Config: Send + Sync {
    /// The port of every origin.
    fn port(&self) -> u16;

    /// The host mode.
    fn host_mode(&self) -> HostMode;

    /// Extra gate hosts as `host:port`, for an SSH forward.
    fn allowed_hosts(&self) -> Vec<String>;
}

/// The port every machine and user starts with.
pub const DEFAULT_PORT: u16 = 7741;

/// A configuration held in memory: the defaults, or what a test sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticConfig {
    /// The port of every origin.
    pub port: u16,
    /// The host mode.
    pub host_mode: HostMode,
    /// Extra gate hosts as `host:port`.
    pub allowed_hosts: Vec<String>,
}

impl Default for StaticConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            host_mode: HostMode::Auto,
            allowed_hosts: Vec::new(),
        }
    }
}

impl Config for StaticConfig {
    fn port(&self) -> u16 {
        self.port
    }

    fn host_mode(&self) -> HostMode {
        self.host_mode
    }

    fn allowed_hosts(&self) -> Vec<String> {
        self.allowed_hosts.clone()
    }
}

/// Which origin a request's `Host` header names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKind {
    /// `hex-gate.localhost:<port>`.
    Gate,
    /// `localhost:<port>`.
    Localhost,
    /// One of the configured `allowed_host` entries.
    Allowed,
    /// `s-<server_id>.hex-gate.localhost:<port>`, carrying the lowercase id.
    Session(String),
    /// Anything else.
    Unknown,
}

/// Classifies a `Host` header.
pub trait Hosts: Send + Sync {
    /// The kind of origin `host` names.
    fn classify(&self, host: &str) -> HostKind;
}

/// The handles one daemon shares across its listeners.
#[derive(Clone)]
pub struct GateState {
    /// Registered sessions.
    pub registry: Arc<dyn Registry>,
    /// Paired browsers.
    pub pairings: Arc<dyn Pairings>,
    /// The signing key.
    pub signer: Arc<dyn Signer>,
    /// The audit log.
    pub audit: Arc<dyn AuditLog>,
    /// The configuration.
    pub config: Arc<dyn Config>,
    /// Host classification.
    pub hosts: Arc<dyn Hosts>,
}

impl GateState {
    /// The state before anything is loaded: default configuration, no key,
    /// no sessions, no pairings and no log. A module router answers from it.
    #[must_use]
    pub fn unwired() -> Self {
        let config: Arc<dyn Config> = Arc::new(StaticConfig::default());
        Self {
            registry: Arc::new(control::EmptyRegistry),
            pairings: Arc::new(pair::NoPairings),
            signer: Arc::new(sign::NoSigner),
            audit: Arc::new(audit::NoAudit),
            hosts: Arc::new(origin::ConfiguredHosts::new(Arc::clone(&config))),
            config,
        }
    }
}

impl fmt::Debug for GateState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GateState").finish_non_exhaustive()
    }
}
