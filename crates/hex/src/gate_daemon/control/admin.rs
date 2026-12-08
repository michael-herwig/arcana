//! What the control routes need beyond [`GateState`](crate::gate_daemon::state::GateState):
//! the key reset and the trust and audit figures of `status`. The daemon
//! holds the key, the trust file and the log, so it implements this.

use crate::gate::proto::AuditHead;
use serde::Serialize;

/// The key a reset made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyReset {
    /// The revoked key.
    pub old_kid: String,
    /// The new active key.
    pub kid: String,
    /// The trust file's `seq` after the reset.
    pub trust_seq: u64,
}

/// Why a key reset did not happen.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    /// The confirmation is not the active key's id.
    #[error("the confirmation is not the active key id")]
    Confirm,
    /// The key could not be replaced; the text is for the log.
    #[error("{0}")]
    Unavailable(String),
}

/// The trust and audit figures `status` reports; `None` where the daemon
/// has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrustStatus {
    /// The trust file's `seq`.
    pub trust_seq: Option<u64>,
    /// The pinned key's id.
    pub pin_kid: Option<String>,
    /// The audit log's last line.
    pub audit: Option<AuditHead>,
}

/// The daemon's key, trust and audit state as the control routes use it.
pub trait KeyAdmin: Send + Sync {
    /// Replaces the signing key when `confirm` is the active key's id: the
    /// signer the daemon serves with changes to the new key before this
    /// returns.
    ///
    /// # Errors
    /// [`KeyError::Confirm`] for a wrong id, [`KeyError::Unavailable`] when
    /// the key could not be replaced.
    fn reset(&self, confirm: &str) -> Result<KeyReset, KeyError>;

    /// The trust seq, the pinned key and the audit head.
    fn status(&self) -> TrustStatus;
}
