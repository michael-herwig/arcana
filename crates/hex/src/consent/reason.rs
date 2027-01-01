//! Why a consent verb exits 1: the `reason` slug, its sentence and its `fix`.

use serde_json::{Map, Value};

use crate::envelope::Outcome;
use crate::gate::invocation;
use crate::gate::verify::VerifyError;

/// The `reason` of an exit 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    Malformed,
    BadSignature,
    WrongType,
    UnsupportedVersion,
    KidMismatch,
    TrustMissing,
    UntrustedKey,
    RevokedKey,
    WrongDecision,
    WrongSession,
    WrongServer,
    WrongEpoch,
    Expired,
    Absent,
    NotCited,
    Replay,
    NotOpen,
    SubjectMismatch,
    NoteMismatch,
    NotLogged,
    AuditFork,
    LogUnreadable,
}

impl Reason {
    /// The slug as the verbs print it.
    pub(super) const fn slug(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::BadSignature => "bad_signature",
            Self::WrongType => "wrong_type",
            Self::UnsupportedVersion => "unsupported_version",
            Self::KidMismatch => "kid_mismatch",
            Self::TrustMissing => "trust_missing",
            Self::UntrustedKey => "untrusted_key",
            Self::RevokedKey => "revoked_key",
            Self::WrongDecision => "wrong_decision",
            Self::WrongSession => "wrong_session",
            Self::WrongServer => "wrong_server",
            Self::WrongEpoch => "wrong_epoch",
            Self::Expired => "expired",
            Self::Absent => "absent",
            Self::NotCited => "not_cited",
            Self::Replay => "replay",
            Self::NotOpen => "not_open",
            Self::SubjectMismatch => "subject_mismatch",
            Self::NoteMismatch => "note_mismatch",
            Self::NotLogged => "not_logged",
            Self::AuditFork => "audit_fork",
            Self::LogUnreadable => "log_unreadable",
        }
    }

    /// What to do about it.
    fn fix(self) -> String {
        let gate = invocation::prefix();
        match self {
            Self::Malformed
            | Self::BadSignature
            | Self::WrongType
            | Self::UnsupportedVersion
            | Self::KidMismatch => "treat the answer as forged and report it".to_owned(),
            Self::TrustMissing | Self::UntrustedKey | Self::RevokedKey => format!(
                "run `{gate} status`; a human runs `{gate} trust accept` or `{gate} key reset`; a revoked key's record is asked again"
            ),
            Self::WrongSession => {
                "the record answers another session, or no goal session file of its goal (hex/goal-session.json in a git directory) names a session id; ask again, or start the goal again".to_owned()
            }
            Self::WrongDecision | Self::WrongServer | Self::WrongEpoch => {
                "the record answers something else; ask again".to_owned()
            }
            Self::Expired => "ask again".to_owned(),
            Self::Absent | Self::NotCited | Self::Replay | Self::NotOpen => {
                "ask again; no console answer applied".to_owned()
            }
            Self::SubjectMismatch | Self::NoteMismatch | Self::NotLogged | Self::AuditFork => {
                "treat as tampering; report it and ask in the session".to_owned()
            }
            Self::LogUnreadable => {
                format!("run `{gate} status`; the audit log lives in the gate's state directory")
            }
        }
    }

    /// The reason a `gate::verify` failure maps to. Called with no server,
    /// epoch or session to bind, the only binding it can refuse is the key id.
    pub(super) const fn of_verify(error: VerifyError) -> Self {
        match error {
            VerifyError::Malformed => Self::Malformed,
            VerifyError::WrongType => Self::WrongType,
            VerifyError::UntrustedKey => Self::UntrustedKey,
            VerifyError::RevokedKey => Self::RevokedKey,
            VerifyError::BadSignature => Self::BadSignature,
            VerifyError::BindingMismatch => Self::KidMismatch,
            VerifyError::Expired => Self::Expired,
            VerifyError::UnsupportedVersion => Self::UnsupportedVersion,
            VerifyError::TrustMissing => Self::TrustMissing,
        }
    }
}

/// A verb that exits 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Failure {
    pub(super) reason: Reason,
    /// One sentence saying what is wrong.
    pub(super) error: String,
}

impl Failure {
    pub(super) fn new(reason: Reason, error: impl Into<String>) -> Self {
        Self {
            reason,
            error: error.into(),
        }
    }

    /// `{ok: false, command, reason, error, fix}` with exit code 1.
    pub(super) fn outcome(&self, command: &str) -> Outcome {
        let fix = self.reason.fix();
        let mut result = Map::new();
        result.insert("ok".to_owned(), Value::Bool(false));
        result.insert("command".to_owned(), Value::from(command));
        result.insert("reason".to_owned(), Value::from(self.reason.slug()));
        result.insert("error".to_owned(), Value::from(self.error.as_str()));
        result.insert("fix".to_owned(), Value::from(fix.as_str()));
        let lines = vec![
            format!("Error: {}: {}", self.reason.slug(), self.error),
            format!("Fix: {fix}"),
        ];
        Outcome::envelope_with(result, lines, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_verify_slug_maps_and_only_the_key_binding_is_a_kid_mismatch() {
        let cases = [
            (VerifyError::Malformed, "malformed"),
            (VerifyError::WrongType, "wrong_type"),
            (VerifyError::UntrustedKey, "untrusted_key"),
            (VerifyError::RevokedKey, "revoked_key"),
            (VerifyError::BadSignature, "bad_signature"),
            (VerifyError::BindingMismatch, "kid_mismatch"),
            (VerifyError::Expired, "expired"),
            (VerifyError::UnsupportedVersion, "unsupported_version"),
            (VerifyError::TrustMissing, "trust_missing"),
        ];
        for (error, slug) in cases {
            assert_eq!(Reason::of_verify(error).slug(), slug);
        }
    }

    #[test]
    fn every_reason_carries_a_fix() {
        let all = [
            Reason::Malformed,
            Reason::BadSignature,
            Reason::WrongType,
            Reason::UnsupportedVersion,
            Reason::KidMismatch,
            Reason::TrustMissing,
            Reason::UntrustedKey,
            Reason::RevokedKey,
            Reason::WrongDecision,
            Reason::WrongSession,
            Reason::WrongServer,
            Reason::WrongEpoch,
            Reason::Expired,
            Reason::Absent,
            Reason::NotCited,
            Reason::Replay,
            Reason::NotOpen,
            Reason::SubjectMismatch,
            Reason::NoteMismatch,
            Reason::NotLogged,
            Reason::AuditFork,
            Reason::LogUnreadable,
        ];
        let mut slugs: Vec<_> = all.iter().map(|reason| reason.slug()).collect();
        slugs.sort_unstable();
        slugs.dedup();
        assert_eq!(slugs.len(), all.len());
        assert!(all.iter().all(|reason| !reason.fix().is_empty()));
    }
}
