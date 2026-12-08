//! The line a decision card shows when the console has no consent path.

use crate::gate::proto::{HealthzGate, HealthzReason, HealthzState};

const NOT_RUNNING: &str = "Answer in the session. hex-gate is not running.";
const NOT_PAIRED: &str = "Answer in the session. This browser is not paired with hex-gate.";
const NO_KEY: &str =
    "Answer in the session. hex-gate's key is missing; answers cannot be verified.";

/// The one read-only line for `gate`, or `None` when the gate runs, this
/// browser is paired and the key is trusted. A gate that cannot say it is
/// paired counts as unpaired, so no cause falls back to an unattested click.
#[must_use]
pub fn fallback_line(gate: &HealthzGate) -> Option<&'static str> {
    match gate.reason {
        Some(
            HealthzReason::KeyMissing | HealthzReason::TrustMissing | HealthzReason::UntrustedKey,
        ) => Some(NO_KEY),
        Some(HealthzReason::NotPaired | HealthzReason::PairingStalled) => Some(NOT_PAIRED),
        Some(_) => Some(NOT_RUNNING),
        None => match (gate.state, gate.paired) {
            (HealthzState::Running, Some(true)) => None,
            (HealthzState::Running, _) => Some(NOT_PAIRED),
            (HealthzState::Starting | HealthzState::Unavailable | HealthzState::Disabled, _) => {
                Some(NOT_RUNNING)
            }
        },
    }
}
