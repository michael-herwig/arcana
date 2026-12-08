//! Live-session plumbing shared by the probes that start a real client: the
//! throwaway project (`project`) and the headless driver (`headless`).

use std::path::PathBuf;

pub(crate) mod headless;
pub(crate) mod project;
pub(crate) mod tmux;
mod transcript;

/// The opt-in a live probe checks before it starts a paid session.
///
/// # Errors
///
/// A message that says how to opt in, when `HEX_PROBE_LIVE` is not `1` or
/// `HEX_PROBE_SCRATCH` is not an absolute path.
pub(crate) fn opt_in_from(live: Option<&str>, scratch: Option<&str>) -> Result<PathBuf, String> {
    const HOW: &str = "a live probe starts a paid client session; opt in with \
        `HEX_PROBE_LIVE=1 HEX_PROBE_SCRATCH=<absolute dir> cargo test -p hex --test probes -- --ignored --exact <probe>::run`";
    if live != Some("1") {
        return Err(format!("HEX_PROBE_LIVE=1 is not set: {HOW}"));
    }
    match scratch.map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => Ok(dir),
        Some(_) => Err(format!("HEX_PROBE_SCRATCH must be an absolute path: {HOW}")),
        None => Err(format!("HEX_PROBE_SCRATCH is not set: {HOW}")),
    }
}

/// [`opt_in_from`] over the process environment; a live probe's first call.
///
/// # Panics
///
/// Fails the calling test at once when the opt-in is missing.
pub(crate) fn require_opt_in() -> PathBuf {
    let live = std::env::var("HEX_PROBE_LIVE").ok();
    let scratch = std::env::var("HEX_PROBE_SCRATCH").ok();
    opt_in_from(live.as_deref(), scratch.as_deref()).unwrap_or_else(|message| panic!("{message}"))
}
