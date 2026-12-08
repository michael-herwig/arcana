//! The daemon's life: one instance per user, started detached, drained on a
//! signal, when idle, when its lock identity changes or when asked.
//!
//! `serve` is the daemon; `start` spawns it and waits for it to answer, or
//! finds the one that runs and settles version skew; `stop` drains it.

mod client;
mod config;
mod keys;
mod knobs;
mod log;
mod run;
mod signals;
mod upkeep;
mod wire;

use std::fmt;
use std::path::{Path, PathBuf};

use crate::paths::{self, PathsError};

pub use client::{Outcome, Stopped, start_outcome, stop_outcome};
pub use run::serve;

/// The exit code of a refusal: a second `serve` while one runs.
const EXIT_REFUSED: u8 = 1;

/// The exit code of an environment failure (`unavailable` and its kin).
const EXIT_ENVIRONMENT: u8 = 3;

/// Why a daemon command failed. [`Error::class`] is the stable name the
/// command surface prints and [`Error::exit_code`] the process exit code.
#[derive(Debug)]
pub enum Error {
    /// Another daemon holds the lock.
    Conflict,
    /// A state path failed its checks, or the audit log was rewound.
    State {
        /// The path that was refused.
        path: PathBuf,
        /// `audit_rewind` for a rewound log, `state_unusable` otherwise.
        reason: &'static str,
        /// What is wrong, naming the path.
        message: String,
    },
    /// A state file was written by a newer build.
    StateTooNew {
        /// The version of the build that wrote it.
        writer: String,
    },
    /// `gate.toml` does not parse or names an unknown key.
    ConfigInvalid {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        message: String,
    },
    /// Another process holds the origin port.
    PortInUse(u16),
    /// The system keeps the origin port back.
    PortExcluded(u16),
    /// The running daemon speaks no protocol this build speaks.
    Incompatible {
        /// The daemon's version.
        daemon: String,
        /// The protocol range it speaks.
        range: [u32; 2],
        /// The protocol this build speaks.
        wanted: u32,
    },
    /// A daemon that failed to start reported this class in its log.
    Reported {
        /// The class the daemon logged.
        class: &'static str,
        /// The daemon's message.
        message: String,
    },
    /// Anything else the environment refused: no daemon answered, a socket,
    /// a file operation, a drain that did not finish.
    Unavailable(String),
}

impl Error {
    /// The stable class name of the failure.
    #[must_use]
    pub const fn class(&self) -> &'static str {
        match self {
            Self::Conflict => "conflict",
            Self::State { .. } => "state_unusable",
            Self::StateTooNew { .. } => "state_too_new",
            Self::ConfigInvalid { .. } => "config_invalid",
            Self::PortInUse(_) => "port_in_use",
            Self::PortExcluded(_) => "port_excluded",
            Self::Incompatible { .. } => "incompatible",
            Self::Reported { class, .. } => class,
            Self::Unavailable(_) => "unavailable",
        }
    }

    /// The process exit code: 1 for a refusal, 3 for the environment.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Conflict => EXIT_REFUSED,
            _ => EXIT_ENVIRONMENT,
        }
    }

    fn state(error: &PathsError) -> Self {
        Self::State {
            path: error.path().to_owned(),
            reason: "state_unusable",
            message: error.to_string(),
        }
    }

    fn unavailable(what: impl fmt::Display) -> Self {
        Self::Unavailable(what.to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let class = self.class();
        match self {
            Self::Conflict => write!(f, "{class}: another hex-gate runs for this user"),
            Self::State {
                reason, message, ..
            } => {
                if *reason == class {
                    write!(f, "{class}: {message}")
                } else {
                    write!(f, "{class} ({reason}): {message}")
                }
            }
            Self::StateTooNew { writer } => write!(
                f,
                "{class}: a state file was written by hex-gate {writer}, which is newer than this build"
            ),
            Self::ConfigInvalid { path, message } => {
                write!(f, "{class}: {}: {message}", path.display())
            }
            Self::PortInUse(port) => {
                write!(
                    f,
                    "{class}: port {port} is in use on the loopback; set `port` in gate.toml"
                )
            }
            Self::PortExcluded(port) => write!(
                f,
                "{class}: port {port} is excluded by the system; see `netsh int ipv4 show excludedportrange protocol=tcp`"
            ),
            Self::Incompatible {
                daemon,
                range: [min, max],
                wanted,
            } => write!(
                f,
                "{class}: the daemon {daemon} speaks protocol {min} to {max}, this build needs {wanted}"
            ),
            Self::Reported { class, message } => write!(f, "{class}: {message}"),
            Self::Unavailable(what) => write!(f, "{class}: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// `count` random bytes as lowercase hex digits.
fn random_hex(count: usize) -> Result<String, Error> {
    use std::fmt::Write as _;

    let mut bytes = vec![0_u8; count];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::unavailable(format!("no random bytes: {error}")))?;
    let mut text = String::with_capacity(count * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        write!(text, "{byte:02x}").ok();
    }
    Ok(text)
}

/// The gate's directories, checked and created.
fn prepared() -> Result<&'static paths::Dirs, Error> {
    let dirs = paths::dirs().map_err(|error| Error::state(&error))?;
    dirs.prepare().map_err(|error| Error::state(&error))?;
    Ok(dirs)
}

/// `gate.lock`, `gate.json` and `control.token` below the run directory.
fn run_file(dirs: &paths::Dirs, name: &str) -> PathBuf {
    dirs.run().join(name)
}

/// The detached daemon's log, newest file.
fn log_file(dirs: &paths::Dirs) -> PathBuf {
    dirs.state().join("log").join("gate.log")
}

/// True when `path` is a missing file.
fn is_missing(error: &PathsError) -> bool {
    std::error::Error::source(error)
        .and_then(|source| source.downcast_ref::<std::io::Error>())
        .is_some_and(|source| source.kind() == std::io::ErrorKind::NotFound)
}

/// Reads a state file the checks accept; `None` when it does not exist.
fn read_state(path: &Path, limit: usize) -> Result<Option<Vec<u8>>, Error> {
    match paths::read_private(path, limit) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if is_missing(&error) => Ok(None),
        Err(error) => Err(Error::state(&error)),
    }
}
