//! The numbers the daemon runs with. Debug builds read a few variables so a
//! test reaches an edge in milliseconds; a release build has no such input.

use std::time::Duration;

use crate::gate_daemon::origin::PROBE_INTERVAL;

/// The control protocol range this daemon speaks.
pub(super) const PROTOCOL: [u32; 2] = [1, 1];

/// The `api.gate` range it relays.
pub(super) const API_GATE: [u32; 2] = [1, 1];

/// Zero registered sessions for this long starts a drain.
const IDLE: Duration = Duration::from_mins(15);

/// How often the lock identity and the control token are checked.
const TICK: Duration = Duration::from_secs(60);

/// How often the sessions are asked for their summaries and the pairing
/// module does its housekeeping.
const POLL: Duration = Duration::from_secs(5);

/// The size at which the log continues in a new file.
const LOG_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(super) struct Knobs {
    pub(super) version: String,
    pub(super) protocol: [u32; 2],
    pub(super) idle: Duration,
    pub(super) tick: Duration,
    pub(super) probe: Duration,
    pub(super) poll: Duration,
    pub(super) log_bytes: u64,
}

impl Knobs {
    pub(super) fn from_env() -> Self {
        Self {
            version: seam("HEX_GATE_VERSION")
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned()),
            protocol: seam("HEX_GATE_PROTOCOL")
                .and_then(|text| range(&text))
                .unwrap_or(PROTOCOL),
            idle: millis("HEX_GATE_IDLE_MS").unwrap_or(IDLE),
            tick: millis("HEX_GATE_TICK_MS").unwrap_or(TICK),
            probe: millis("HEX_GATE_PROBE_MS").unwrap_or(PROBE_INTERVAL),
            poll: millis("HEX_GATE_POLL_MS").unwrap_or(POLL),
            log_bytes: seam("HEX_GATE_LOG_BYTES")
                .and_then(|text| text.parse().ok())
                .filter(|bytes| *bytes > 0)
                .unwrap_or(LOG_BYTES),
        }
    }
}

#[cfg(debug_assertions)]
fn seam(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

#[cfg(not(debug_assertions))]
fn seam(_name: &str) -> Option<String> {
    None
}

fn millis(name: &str) -> Option<Duration> {
    seam(name)
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis)
}

fn range(text: &str) -> Option<[u32; 2]> {
    let (min, max) = text.split_once(',')?;
    let (min, max) = (min.trim().parse().ok()?, max.trim().parse().ok()?);
    (min <= max).then_some([min, max])
}

/// The `(major, minor, patch)` of a version; a part that is not a number
/// counts as 0, and a pre-release or build suffix is dropped.
pub(super) fn version_key(version: &str) -> (u64, u64, u64) {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts = core.split('.').map(|part| part.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert!(version_key("0.10.0") > version_key("0.9.9"));
        assert_eq!(version_key("1.0.0-rc.1"), version_key("1.0.0"));
        assert!(version_key("0.0.9") < version_key("0.1.0"));
        assert_eq!(version_key("junk"), (0, 0, 0));
    }

    #[test]
    fn a_protocol_range_needs_min_not_above_max() {
        assert_eq!(range("2,3"), Some([2, 3]));
        assert_eq!(range("3,2"), None);
        assert_eq!(range("2"), None);
    }
}
