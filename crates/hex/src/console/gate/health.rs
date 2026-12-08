//! The `gate` object of `/healthz`: whether this session reaches a running,
//! paired gate daemon, and if not, why.

use std::sync::{Mutex, PoisonError};

use serde_json::Value;

use crate::gate::proto::{HealthzGate, HealthzReason, HealthzState};

/// What the registration task last reported; one per process, like the server.
static GATE: Mutex<Option<HealthzGate>> = Mutex::new(None);

/// The gate when `console.gate` is `off`.
pub(super) const fn disabled() -> HealthzGate {
    HealthzGate {
        state: HealthzState::Disabled,
        origin: None,
        version: None,
        paired: None,
        reason: Some(HealthzReason::Disabled),
    }
}

/// The gate while the daemon is being started.
pub(super) const fn starting() -> HealthzGate {
    HealthzGate {
        state: HealthzState::Starting,
        origin: None,
        version: None,
        paired: None,
        reason: None,
    }
}

/// Replaces what `/healthz` reports.
pub(super) fn set(gate: HealthzGate) {
    *GATE.lock().unwrap_or_else(PoisonError::into_inner) = Some(gate);
}

/// The `gate` object: `state`, `origin`, `version`, `paired` and `reason`.
/// Until the registration task reports, the gate is disabled.
#[must_use]
pub fn snapshot() -> Value {
    let gate = GATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(disabled);
    serde_json::to_value(gate).unwrap_or(Value::Null)
}
