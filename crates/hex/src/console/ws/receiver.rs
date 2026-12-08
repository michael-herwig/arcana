//! The effective receiver of a comment, a reply or a reassigned item: the
//! action's own `to`, authorised here and never inherited from a thread.

use std::path::Path;

use crate::console::ConsoleState;
use crate::console::activity::lock::pid_alive;
use crate::console::error::Error;
use crate::console::model::{Ancestor, Credential, Registration, SessionLock};
use crate::console::paths;
use crate::console::runfiles::{self, RunFileError};

/// The word that stores a thread and writes no item.
pub(super) const NOBODY: &str = "none";

/// Where the input of an action goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Receiver {
    /// The serving session's inbox.
    Here,
    /// Nobody: the thread is stored and no item is written.
    Nobody,
    /// Another live session of the clone, verified here.
    Session(String),
}

impl Receiver {
    /// The `to` an event stores: absent for the serving session.
    pub(super) fn stored(&self) -> Option<String> {
        match self {
            Self::Here => None,
            Self::Nobody => Some(NOBODY.to_owned()),
            Self::Session(id) => Some(id.clone()),
        }
    }
}

/// The session id this server vouches for in a routed item.
pub(super) fn verifier(state: &ConsoleState) -> String {
    state
        .session
        .snapshot()
        .session_id
        .unwrap_or_else(|| state.config.server_id.clone())
}

fn needs_the_gate() -> Error {
    Error::policy("sending to another session needs the gate")
        .with_hint("Open the console through the gate, or send it to this session.")
}

/// Resolves `to` for an action that arrived with `credential`.
///
/// # Errors
/// `policy` for another session without credential `paired`, `conflict` when
/// that session is not live in this clone, `invalid_input` for an id that is
/// no file name part.
pub(super) fn resolve(
    state: &ConsoleState,
    to: Option<&str>,
    credential: Credential,
) -> Result<Receiver, Error> {
    let Some(to) = to else {
        return Ok(Receiver::Here);
    };
    if to == NOBODY {
        return Ok(Receiver::Nobody);
    }
    if state.session.snapshot().session_id.as_deref() == Some(to) {
        return Ok(Receiver::Here);
    }
    other_session(state, to, credential)?;
    Ok(Receiver::Session(to.to_owned()))
}

/// Authorises sending to `session`, another session than this one.
///
/// # Errors
/// As [`resolve`].
pub(super) fn other_session(
    state: &ConsoleState,
    session: &str,
    credential: Credential,
) -> Result<(), Error> {
    if credential != Credential::Paired {
        return Err(needs_the_gate());
    }
    ensure_live(&state.config.common_dir, session)
}

/// A session of this clone that holds an adoption lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Peer {
    /// The session id.
    pub(crate) session: String,
    /// The worktree directory name its server runs in; empty when its registration is gone.
    pub(crate) worktree: String,
    /// Whether [`resolve`] would accept it as a target.
    pub(crate) live: bool,
}

/// Every session whose adoption lock lies in `common_dir`, by session id.
/// An unreadable lock or directory lists nothing for that entry.
pub(crate) fn peers(common_dir: &Path) -> Vec<Peer> {
    let Ok(entries) = std::fs::read_dir(paths::sessions_dir(common_dir)) else {
        return Vec::new();
    };
    let mut found: Vec<Peer> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let session = name.strip_suffix(".json")?.to_owned();
            let lock: SessionLock = runfiles::read_versioned(&entry.path(), 1).ok()?;
            let registration: Option<Registration> =
                paths::registration_file(common_dir, &lock.server_id)
                    .ok()
                    .and_then(|path| runfiles::read_versioned(&path, 1).ok());
            let worktree = registration
                .as_ref()
                .and_then(|found| Path::new(&found.worktree).file_name())
                .map_or_default(|name| name.to_string_lossy().into_owned());
            let live = ensure_live(common_dir, &session).is_ok();
            Some(Peer {
                session,
                worktree,
                live,
            })
        })
        .collect();
    found.sort_by(|a, b| a.session.cmp(&b.session));
    found
}

fn session_ended() -> Error {
    Error::conflict("session ended").with_hint("The draft is kept. Send it to another session.")
}

/// A run file that is gone or unreadable is none; another fault is the caller's.
fn found<T>(read: Result<T, RunFileError>) -> Result<Option<T>, Error> {
    match read {
        Ok(value) => Ok(Some(value)),
        Err(RunFileError::Missing(_) | RunFileError::Corrupt { .. }) => Ok(None),
        Err(error) => Err(Error::from(error)),
    }
}

/// The target is live when its adoption lock names a server whose
/// registration exists and whose process is alive with the recorded start
/// time. The lock exists only for a server that runs with push.
fn ensure_live(common_dir: &Path, session: &str) -> Result<(), Error> {
    let lock: Option<SessionLock> = found(runfiles::read_versioned(
        &paths::session_lock_file(common_dir, session)?,
        1,
    ))?;
    let Some(lock) = lock else {
        return Err(session_ended());
    };
    let registration: Option<Registration> = found(runfiles::read_versioned(
        &paths::registration_file(common_dir, &lock.server_id)?,
        1,
    ))?;
    match registration {
        Some(found) if pid_alive(found.pid) && ancestry_current(&found.ancestry) => Ok(()),
        _ => Err(session_ended()),
    }
}

/// Whether the nearest ancestor the server recorded still runs with the
/// recorded start time; a reused process id fails here. A server that
/// recorded no ancestry has nothing to compare.
fn ancestry_current(ancestry: &[Ancestor]) -> bool {
    let Some(nearest) = ancestry.first() else {
        return true;
    };
    #[cfg(target_os = "linux")]
    {
        started_at(nearest.pid).is_some_and(|now| now.abs_diff(nearest.start_time) <= 1)
    }
    // shortcut: start times are read from /proc only; elsewhere a live pid counts, upgrade with the platform's process table.
    #[cfg(not(target_os = "linux"))]
    {
        pid_alive(nearest.pid)
    }
}

/// The start time of `pid` in seconds since the epoch, from `/proc`.
#[cfg(target_os = "linux")]
fn started_at(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name may hold spaces and parentheses; the fields follow the last `)`.
    let (_, rest) = stat.rsplit_once(')')?;
    let ticks: u64 = rest.split_whitespace().nth(19)?.parse().ok()?;
    let boot: u64 = std::fs::read_to_string("/proc/stat")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    // shortcut: 100 clock ticks a second, as the registration's ancestry assumes.
    Some(boot + ticks.div_euclid(100))
}
