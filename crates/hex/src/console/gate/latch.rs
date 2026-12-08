//! The latch: after the daemon's key is reset, envelopes of the old and the
//! new key are refused until a person accepts the new pin.

use super::input::armed;
use crate::console::ConsoleState;

/// Whether the latch refuses consent envelopes: the trust files this session
/// follows changed their key or sequence after it started, so it refuses
/// every envelope until it restarts. False for a session the daemon has not
/// armed.
#[must_use]
pub fn latched(state: &ConsoleState) -> bool {
    armed(state).is_some_and(|link| link.with_watch(|watch| watch.latched()))
}
