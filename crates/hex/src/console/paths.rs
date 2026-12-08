//! Where the console keeps its files: the run-file tree under the git common
//! directory and the per-user state directory. Every id that becomes a path
//! component is checked first, so a hostile id cannot leave its directory.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::error::Error;

/// The run-file directory under the git common directory.
#[must_use]
pub fn console_dir(common_dir: &Path) -> PathBuf {
    common_dir.join("hex").join("console")
}

/// True when `id` may be a single path component: ASCII letters, digits, `-`
/// and `_`, 1 to 128 characters. Claude session ids, ULIDs and action ids all fit.
#[must_use]
pub fn is_safe_component(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn component(kind: &str, id: &str) -> Result<(), Error> {
    if is_safe_component(id) {
        Ok(())
    } else {
        Err(Error::invalid_input(format!(
            "{kind} is not a valid file name part"
        )))
    }
}

/// The comment directory key of a record: the first 16 hex digits of the
/// SHA-256 of its repo-relative path.
#[must_use]
pub fn comment_key(record: &str) -> String {
    let digest = Sha256::digest(record.as_bytes());
    digest
        .iter()
        .take(8)
        .fold(String::new(), |key, byte| format!("{key}{byte:02x}"))
}

/// `comments/<key>/` of a record.
#[must_use]
pub fn comments_dir(common_dir: &Path, record: &str) -> PathBuf {
    console_dir(common_dir)
        .join("comments")
        .join(comment_key(record))
}

/// The event file of one comment action.
///
/// # Errors
/// `invalid_input` when `action_id` is not a safe path component.
pub fn comment_file(common_dir: &Path, record: &str, action_id: &str) -> Result<PathBuf, Error> {
    component("action id", action_id)?;
    Ok(comments_dir(common_dir, record).join(format!("{action_id}.json")))
}

/// `inbox/<session id>/`.
///
/// # Errors
/// `invalid_input` when `session_id` is not a safe path component.
pub fn inbox_dir(common_dir: &Path, session_id: &str) -> Result<PathBuf, Error> {
    component("session id", session_id)?;
    Ok(console_dir(common_dir).join("inbox").join(session_id))
}

/// `inbox/_unbound/<server id>/`: where items wait until the session is known.
///
/// # Errors
/// `invalid_input` when `server_id` is not a safe path component.
pub fn inbox_unbound_dir(common_dir: &Path, server_id: &str) -> Result<PathBuf, Error> {
    component("server id", server_id)?;
    Ok(console_dir(common_dir)
        .join("inbox")
        .join("_unbound")
        .join(server_id))
}

/// The file of one inbox item in `dir`.
///
/// # Errors
/// `invalid_input` when `action_id` is not a safe path component.
pub fn inbox_file(dir: &Path, action_id: &str) -> Result<PathBuf, Error> {
    component("action id", action_id)?;
    Ok(dir.join(format!("{action_id}.json")))
}

/// `servers/`: the registrations.
#[must_use]
pub fn servers_dir(common_dir: &Path) -> PathBuf {
    console_dir(common_dir).join("servers")
}

/// `servers/<server id>.json`.
///
/// # Errors
/// `invalid_input` when `server_id` is not a safe path component.
pub fn registration_file(common_dir: &Path, server_id: &str) -> Result<PathBuf, Error> {
    component("server id", server_id)?;
    Ok(servers_dir(common_dir).join(format!("{server_id}.json")))
}

/// `sessions/`: the adoption locks.
#[must_use]
pub fn sessions_dir(common_dir: &Path) -> PathBuf {
    console_dir(common_dir).join("sessions")
}

/// `sessions/<session id>.json`: the session's adoption lock.
///
/// # Errors
/// `invalid_input` when `session_id` is not a safe path component.
pub fn session_lock_file(common_dir: &Path, session_id: &str) -> Result<PathBuf, Error> {
    component("session id", session_id)?;
    Ok(sessions_dir(common_dir).join(format!("{session_id}.json")))
}

/// `sessions/<session id>/`: per-session scratch such as the hook breaker file.
///
/// # Errors
/// `invalid_input` when `session_id` is not a safe path component.
pub fn session_scratch_dir(common_dir: &Path, session_id: &str) -> Result<PathBuf, Error> {
    component("session id", session_id)?;
    Ok(sessions_dir(common_dir).join(session_id))
}

/// `witness/`: the turn witness files.
#[must_use]
pub fn witness_dir(common_dir: &Path) -> PathBuf {
    console_dir(common_dir).join("witness")
}

/// `gate-head.json`.
#[must_use]
pub fn gate_head_file(common_dir: &Path) -> PathBuf {
    console_dir(common_dir).join("gate-head.json")
}

/// The git common directory of the worktree at `worktree`, as a real path.
///
/// # Errors
/// `unavailable` when `worktree` is not inside a git repository.
pub fn common_dir(worktree: &Path) -> Result<PathBuf, Error> {
    let out = crate::git::run(worktree, &["rev-parse", "--git-common-dir"]);
    let line = out.stdout.trim();
    if !out.success() || line.is_empty() {
        return Err(Error::unavailable("not a git repository"));
    }
    let joined = worktree.join(line);
    dunce::canonicalize(&joined).map_err(|error| {
        Error::unavailable(format!("the git common directory is unreadable: {error}"))
    })
}

/// The platforms whose user state directory differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Linux and other Unix systems.
    Unix,
    /// macOS.
    Macos,
    /// Windows.
    Windows,
}

impl Platform {
    /// The platform this binary runs on.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Unix
        }
    }
}

/// The per-user state directory (the parent of `hex/`), from an environment
/// lookup: `XDG_STATE_HOME` or `~/.local/state` on Unix, `~/Library/Application
/// Support` on macOS, `%LOCALAPPDATA%` on Windows. `None` when the variables
/// it needs are unset or empty.
#[must_use]
pub fn user_state_dir_from(
    platform: Platform,
    get: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let var = |name: &str| {
        get(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    match platform {
        Platform::Unix => var("XDG_STATE_HOME")
            .filter(|dir| dir.is_absolute())
            .or_else(|| var("HOME").map(|home| home.join(".local").join("state"))),
        Platform::Macos => var("HOME").map(|home| home.join("Library").join("Application Support")),
        Platform::Windows => var("LOCALAPPDATA"),
    }
}

/// [`user_state_dir_from`] over the process environment.
#[must_use]
pub fn user_state_dir() -> Option<PathBuf> {
    user_state_dir_from(Platform::current(), |name| std::env::var_os(name))
}

/// `<user state dir>/hex/console-prefs.json`.
#[must_use]
pub fn prefs_file(user_state_dir: &Path) -> PathBuf {
    user_state_dir.join("hex").join("console-prefs.json")
}

/// `<user state dir>/hex/idle-probe.json`: the result of a local probe run.
#[must_use]
pub fn idle_probe_file(user_state_dir: &Path) -> PathBuf {
    user_state_dir.join("hex").join("idle-probe.json")
}
