//! The audit heads this session has seen, kept in `gate-head.json` so a fork
//! of the daemon's log is caught after a restart.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::consent::Stop;
use crate::console::ConsoleState;
use crate::console::error::Error;
use crate::console::{paths, runfiles};
use crate::gate::audit::{self, AuditError, Entry};
use crate::gate::proto::{self, AuditEvent, AuditLine, ConsentBody};

/// Version of `gate-head.json`.
const SCHEMA_VERSION: u32 = 1;

/// `gate-head.json`: the last line of the daemon's log this session read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HeadFile {
    schema_version: u32,
    seq: u64,
    head: String,
}

/// A line of the log and the hash of its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Head {
    pub(super) seq: u64,
    pub(super) head: String,
}

/// The last audit head this session verified, if any.
///
/// # Errors
/// `unavailable` when `gate-head.json` cannot be read or is not a head.
pub fn last(state: &ConsoleState) -> Result<Option<String>, Error> {
    Ok(load(state)?.map(|head| head.head))
}

fn unavailable(what: impl std::fmt::Display) -> Error {
    Error::unavailable(format!("gate-head.json: {what}"))
}

fn load(state: &ConsoleState) -> Result<Option<Head>, Error> {
    let path = paths::gate_head_file(&state.config.common_dir);
    match runfiles::read_versioned::<HeadFile>(&path, SCHEMA_VERSION) {
        Ok(file) if file.head.len() == 64 && file.head.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(Some(Head {
                seq: file.seq,
                head: file.head,
            }))
        }
        Ok(_) => Err(unavailable("the head is not a SHA-256 digest")),
        Err(runfiles::RunFileError::Missing(_)) => Ok(None),
        Err(error) => Err(unavailable(error)),
    }
}

/// Stores `head` unless the file already holds a later line. A head never
/// moves back: a receipt for an older entry leaves it.
fn advance(state: &ConsoleState, head: &Head) -> Result<(), Error> {
    if load(state)?.is_some_and(|known| known.seq >= head.seq) {
        return Ok(());
    }
    let file = HeadFile {
        schema_version: SCHEMA_VERSION,
        seq: head.seq,
        head: head.head.clone(),
    };
    runfiles::replace_json(&paths::gate_head_file(&state.config.common_dir), &file)
        .map_err(unavailable)
}

/// Checks the `consent` entry `claims` points at and the log's chain up to it
/// against the head this session stored, then stores the head it reached.
///
/// A log that does not extend the stored head, or whose links break, is
/// `audit_fork`; an entry that is absent or names another envelope is
/// `not_logged`. With no stored head the chain is read from the entry alone.
pub(super) fn check(
    state: &ConsoleState,
    log_dir: &Path,
    claims: &ConsentBody,
    envelope_sha256: &str,
) -> Result<(), Stop> {
    let at = claims.audit.seq;
    let known = load(state)?;
    // Past the head the chain is read from the head; at or below it, from the
    // entry up to the head, which the chain must then reach again.
    let (from, prev, to) = match &known {
        Some(head) if at > head.seq => (head.seq + 1, head.head.as_str(), at),
        Some(head) => (at, claims.audit.prev.as_str(), head.seq),
        None => (at, claims.audit.prev.as_str(), at),
    };
    let entries = audit::read(log_dir, from, to).map_err(|error| match error {
        AuditError::Unreadable => Stop::Fault(Error::unavailable(error.to_string())),
        AuditError::Missing(seq) if seq == at => Stop::Refused("not_logged"),
        _ => Stop::Refused("audit_fork"),
    })?;
    let reached = audit::check_links(prev, &entries).map_err(|_| Stop::Refused("audit_fork"))?;
    if known
        .as_ref()
        .is_some_and(|head| to == head.seq && reached != head.head)
    {
        return Err(Stop::Refused("audit_fork"));
    }
    let logged = entries.iter().find(|entry| entry.seq == at);
    if !logged.is_some_and(|entry| names(entry, claims, envelope_sha256)) {
        return Err(Stop::Refused("not_logged"));
    }
    if known.is_none_or(|head| to > head.seq) {
        advance(
            state,
            &Head {
                seq: to,
                head: reached,
            },
        )?;
    }
    Ok(())
}

/// Whether `entry` is the `consent` line the envelope was logged as: this
/// envelope's hash and nonce, and the position the envelope signed.
fn names(entry: &Entry, claims: &ConsentBody, envelope_sha256: &str) -> bool {
    let Ok(line) = proto::from_slice::<AuditLine>(&entry.raw) else {
        return false;
    };
    let AuditEvent::Consent(logged) = line.event else {
        return false;
    };
    line.prev == claims.audit.prev
        && logged.envelope_sha256.eq_ignore_ascii_case(envelope_sha256)
        && logged.nonce == claims.nonce
        && logged.decision_id == claims.decision_id
}
