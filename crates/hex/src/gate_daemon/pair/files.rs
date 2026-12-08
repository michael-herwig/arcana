//! The pairing files: `pairings.json` and `pair-offer.json` in the state
//! directory, and the `pair-<id>.html` pages in the runtime directory.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::paths::{self, PathsError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::clock::{iso, parse_iso};
use super::proof::{DeviceJwk, parse_jwk};

const PAIRINGS: &str = "pairings.json";
const OFFER: &str = "pair-offer.json";
const LIMIT: usize = 1024 * 1024;

/// Why a pairing file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// The path failed its checks or an operating-system call.
    #[error(transparent)]
    Paths(#[from] PathsError),
    /// The file is not what this version writes.
    #[error("{0} is not a valid pairings file")]
    Invalid(PathBuf),
}

/// One paired browser as the daemon keeps it.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    pub(crate) id: String,
    pub(crate) origin: String,
    pub(crate) created_ms: u64,
    pub(crate) last_seen_ms: u64,
    pub(crate) cookie_sha256: String,
    pub(crate) jwk: DeviceJwk,
    pub(crate) ua: String,
}

#[derive(Serialize, Deserialize)]
struct Row {
    id: String,
    origin: String,
    created: String,
    last_seen: String,
    cookie_sha256: String,
    device_jwk: Value,
    ua: String,
}

#[derive(Serialize, Deserialize)]
struct Table {
    schema_version: u32,
    pairings: Vec<Row>,
}

fn missing(error: &PathsError) -> bool {
    std::error::Error::source(error)
        .and_then(|source| source.downcast_ref::<io::Error>())
        .is_some_and(|source| source.kind() == io::ErrorKind::NotFound)
}

/// Reads `pairings.json`; a missing file is no pairings.
pub(crate) fn load(state_dir: &Path) -> Result<Vec<Record>, FileError> {
    let path = state_dir.join(PAIRINGS);
    let bytes = match paths::read_private(&path, LIMIT) {
        Ok(bytes) => bytes,
        Err(error) if missing(&error) => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let invalid = || FileError::Invalid(path.clone());
    let table: Table = crate::gate::proto::from_slice(&bytes).map_err(|_| invalid())?;
    if table.schema_version != 1 {
        return Err(invalid());
    }
    table
        .pairings
        .into_iter()
        .map(|row| {
            Ok(Record {
                id: row.id,
                origin: row.origin,
                created_ms: parse_iso(&row.created).ok_or_else(invalid)?,
                last_seen_ms: parse_iso(&row.last_seen).ok_or_else(invalid)?,
                cookie_sha256: row.cookie_sha256,
                jwk: parse_jwk(&row.device_jwk).map_err(|_| invalid())?,
                ua: row.ua,
            })
        })
        .collect()
}

/// Writes `pairings.json`, oldest pairing first, atomically with mode 0600.
pub(crate) fn save(state_dir: &Path, records: &[Record]) -> Result<(), FileError> {
    let mut rows: Vec<&Record> = records.iter().collect();
    rows.sort_by(|a, b| (a.created_ms, &a.id).cmp(&(b.created_ms, &b.id)));
    let table = Table {
        schema_version: 1,
        pairings: rows
            .into_iter()
            .map(|record| Row {
                id: record.id.clone(),
                origin: record.origin.clone(),
                created: iso(record.created_ms),
                last_seen: iso(record.last_seen_ms),
                cookie_sha256: record.cookie_sha256.clone(),
                device_jwk: record.jwk.to_json(),
                ua: record.ua.clone(),
            })
            .collect(),
    };
    let bytes = serde_json::to_vec_pretty(&table)
        .map_err(|_| FileError::Invalid(state_dir.join(PAIRINGS)))?;
    Ok(paths::write_private(&state_dir.join(PAIRINGS), &bytes)?)
}

/// When the last pairing page was offered and the last `POST /pair` came.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OfferClock {
    #[serde(default)]
    pub(crate) last_offer_at: Option<u64>,
    #[serde(default)]
    pub(crate) last_post_at: Option<u64>,
}

/// Reads `pair-offer.json`; a missing or unreadable file is a clock never set.
pub(crate) fn load_offer(state_dir: &Path) -> OfferClock {
    paths::read_private(&state_dir.join(OFFER), LIMIT)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Writes `pair-offer.json`. The clock only paces offers, so a failure is
/// logged and the pairing goes on.
pub(crate) fn save_offer(state_dir: &Path, clock: OfferClock) {
    let written = serde_json::to_vec(&clock)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            paths::write_private(&state_dir.join(OFFER), &bytes).map_err(|error| error.to_string())
        });
    if let Err(error) = written {
        tracing::warn!(%error, "the pairing offer clock was not written");
    }
}

/// True for the name of a pairing page.
fn is_page(name: &str) -> bool {
    name.starts_with("pair-")
        && Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("html"))
}

/// Removes every pairing page of an earlier run.
pub(crate) fn sweep(run_dir: &Path) {
    let Ok(entries) = fs::read_dir(run_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(is_page) {
            remove_page(&entry.path());
        }
    }
}

/// Removes one pairing page; one that is already gone is not an error.
pub(crate) fn remove_page(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!(%error, "a pairing page was not removed"),
    }
}

/// Writes the page `pair-<id>.html` with mode 0600 and returns its path.
pub(crate) fn write_page(run_dir: &Path, id: &str, html: &str) -> Result<PathBuf, FileError> {
    let path = run_dir.join(format!("pair-{id}.html"));
    paths::write_private(&path, html.as_bytes())?;
    Ok(path)
}
