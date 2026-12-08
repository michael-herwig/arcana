//! The hook's circuit breaker: after two consecutive failures the hook skips
//! the server for 30 s. State lives in `console/sessions/<session id>/breaker.json`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::console::{paths, runfiles};

/// Consecutive failures that open the breaker.
const THRESHOLD: u32 = 2;
/// Seconds the open breaker skips the server.
const OPEN_SECS: u64 = 30;

#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    #[serde(default = "one")]
    schema_version: u32,
    failures: u32,
    open_until: u64,
}

const fn one() -> u32 {
    1
}

/// Seconds since the epoch.
pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn file(common_dir: &Path, session_id: &str) -> Option<PathBuf> {
    paths::session_scratch_dir(common_dir, session_id)
        .ok()
        .map(|dir| dir.join("breaker.json"))
}

fn load(path: &Path) -> State {
    // A missing or unreadable breaker file means a closed breaker.
    runfiles::read_versioned::<State>(path, 1).unwrap_or_default()
}

/// Whether the breaker is open at `now`.
pub(super) fn is_open(common_dir: &Path, session_id: &str, now: u64) -> bool {
    file(common_dir, session_id).is_some_and(|path| load(&path).open_until > now)
}

/// Records one call's result at `now`: a success closes the breaker, a
/// failure counts toward opening it.
pub(super) fn record(common_dir: &Path, session_id: &str, succeeded: bool, now: u64) {
    let Some(path) = file(common_dir, session_id) else {
        return;
    };
    // The breaker is advisory: a write that fails leaves the breaker closed and the hook still exits 0.
    // So it is written unsynced: an fsync here put seconds on a refused connection's hook call.
    if succeeded {
        let _ = runfiles::remove(&path);
        return;
    }
    let mut state = load(&path);
    state.schema_version = 1;
    state.failures = state.failures.saturating_add(1);
    if state.failures >= THRESHOLD {
        state.open_until = now + OPEN_SECS;
        state.failures = 0;
    }
    if let Some(dir) = path.parent() {
        let _ =
            runfiles::ensure_dir(dir).and_then(|()| runfiles::replace_json_unsynced(&path, &state));
    }
}

#[cfg(test)]
mod tests {
    use super::{is_open, record};

    #[test]
    fn two_failures_open_it_for_thirty_seconds_and_a_success_resets() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let common = dir.path().join("console-parent");
        std::fs::create_dir_all(&common).unwrap_or_else(|error| panic!("{error}"));
        record(&common, "s", false, 100);
        assert!(!is_open(&common, "s", 100));
        record(&common, "s", false, 100);
        assert!(is_open(&common, "s", 129));
        assert!(!is_open(&common, "s", 130));
        record(&common, "s", true, 131);
        record(&common, "s", false, 131);
        assert!(!is_open(&common, "s", 131));
    }
}
