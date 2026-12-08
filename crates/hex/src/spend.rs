//! The spend file `hex statusline` writes: `<git common dir>/hex/spend/<session id>.json`.

use std::io;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::py::utc_stamp_of;
use crate::rundir::{self, RunDir, RunDirError};

/// The `schema_version` of a spend file.
pub const SCHEMA_VERSION: u32 = 1;

/// A reading at least this old counts as stale: 15 minutes.
pub const STALE_AFTER_SECS: u64 = 15 * 60;

/// The directory below `hex/` that holds the files.
const DIR: &str = "spend";

/// The largest spend file a read accepts; a real one is well under 300 bytes.
const MAX_BYTES: usize = 4096;

/// What the client last reported about spend.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// The client session id.
    pub session_id: String,
    /// Cost so far in USD; may exclude subagents.
    pub cost_usd: Option<f64>,
    /// Share of the five-hour limit used.
    pub five_hour_pct: Option<f64>,
    /// Share of the seven-day limit used.
    pub seven_day_pct: Option<f64>,
    /// When the five-hour window resets, RFC 3339 UTC.
    pub resets_at: Option<String>,
    /// When the reading was written, RFC 3339 UTC.
    pub at: String,
    /// Seconds between `at` and now.
    pub age_secs: u64,
}

impl Reading {
    /// True when the reading is [`STALE_AFTER_SECS`] old or older.
    #[must_use]
    pub const fn is_stale(&self) -> bool {
        self.age_secs >= STALE_AFTER_SECS
    }
}

/// The figures of one reading, before a session id and a time are attached.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sample {
    pub(crate) cost_usd: Option<f64>,
    pub(crate) five_hour_pct: Option<f64>,
    pub(crate) seven_day_pct: Option<f64>,
    pub(crate) resets_at: Option<String>,
}

/// The file as stored; the key order is the contract.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    schema_version: u32,
    session_id: String,
    #[serde(flatten)]
    sample: Sample,
    at: String,
}

fn file_name(session_id: &str) -> Result<String, RunDirError> {
    rundir::check_id(session_id).map(|id| format!("{id}.json"))
}

fn bad_file(path: PathBuf, why: &str) -> RunDirError {
    RunDirError::Io {
        path,
        source: io::Error::new(io::ErrorKind::InvalidData, why.to_owned()),
    }
}

/// Writes `sample` as the reading of `session_id` at `now`, replacing the
/// session's earlier one.
///
/// # Errors
/// [`RunDirError::BadId`] for a session id that is not an id, and any
/// run-file failure (an unsafe directory, an operating-system error).
pub(crate) fn record(
    common_dir: &Path,
    session_id: &str,
    sample: &Sample,
    now: Timestamp,
) -> Result<(), RunDirError> {
    let name = file_name(session_id)?;
    let run = RunDir::open(common_dir, true)?;
    let stored = Stored {
        schema_version: SCHEMA_VERSION,
        session_id: session_id.to_owned(),
        sample: sample.clone(),
        at: utc_stamp_of(now),
    };
    let bytes = serde_json::to_vec(&stored)
        .map_err(|error| bad_file(run.path().join(DIR).join(&name), &error.to_string()))?;
    run.replace(&[DIR], &name, &bytes).map(drop)
}

/// The reading of `session_id`, or `None` when the client wrote none.
///
/// # Errors
/// [`RunDirError::BadId`] for a session id that is not an id,
/// [`RunDirError::Unsafe`] for a file that is a symlink, hard-linked,
/// foreign-owned or loose in mode, and
/// [`RunDirError::Io`] for a file that is not a reading of this session.
pub fn reading(common_dir: &Path, session_id: &str) -> Result<Option<Reading>, RunDirError> {
    let name = file_name(session_id)?;
    let run = match RunDir::open(common_dir, false) {
        Ok(run) => run,
        Err(RunDirError::Missing(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let bytes = match run.read(&[DIR], &name, MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(RunDirError::Missing(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let path = run.path().join(DIR).join(&name);
    let stored: Stored = serde_json::from_slice(&bytes)
        .map_err(|error| bad_file(path.clone(), &error.to_string()))?;
    if stored.schema_version != SCHEMA_VERSION || stored.session_id != session_id {
        return Err(bad_file(path, "not a spend reading of this session"));
    }
    let at: Timestamp = stored
        .at
        .parse()
        .map_err(|error| bad_file(path, &format!("`at` is not a time: {error}")))?;
    // A clock set back makes the reading newer than now; it is fresh, not negative.
    let age = Timestamp::now().as_second().saturating_sub(at.as_second());
    Ok(Some(Reading {
        session_id: stored.session_id,
        cost_usd: stored.sample.cost_usd,
        five_hour_pct: stored.sample.five_hour_pct,
        seven_day_pct: stored.sample.seven_day_pct,
        resets_at: stored.sample.resets_at,
        at: stored.at,
        age_secs: u64::try_from(age).unwrap_or(0),
    }))
}
