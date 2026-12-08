//! The audit log the daemon appends to and the spine reads: a chain of JSON
//! lines, each naming the SHA-256 of the line before it.

use std::fmt;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::proto::{self, AuditEvent, AuditLine};

/// The `prev` of the first line: 64 zeros.
pub const FIRST_PREV: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The largest line the daemon writes, newline excluded.
const MAX_LINE_BYTES: usize = 64 * 1024;

/// One log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The line's position, from 1, across rotated files.
    pub seq: u64,
    /// The event name.
    pub event: String,
    /// The SHA-256 hex of the previous line's bytes.
    pub prev: String,
    /// The line's bytes without its newline, which the next `prev` hashes.
    pub raw: Vec<u8>,
}

/// Why the log could not be read or its chain does not hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditError {
    /// The directory or a log file in it cannot be read.
    Unreadable,
    /// A line is blank, over the size limit, not JSON or not a log line.
    Malformed,
    /// No line has this `seq` although the range asked for it.
    Missing(u64),
    /// Two lines claim this `seq`.
    Duplicate(u64),
    /// The line with this `seq` does not follow the one before it.
    Broken(u64),
}

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable => write!(f, "the audit log cannot be read"),
            Self::Malformed => write!(f, "an audit log line does not parse"),
            Self::Missing(seq) => write!(f, "the audit log has no line {seq}"),
            Self::Duplicate(seq) => write!(f, "the audit log has two lines {seq}"),
            Self::Broken(seq) => write!(f, "the audit chain breaks at line {seq}"),
        }
    }
}

impl std::error::Error for AuditError {}

/// The log files of `dir`: `audit.jsonl` and every `audit-<n>.jsonl`. Their
/// order is the lines' `seq`, never the names.
fn log_files(dir: &Path) -> Result<Vec<PathBuf>, AuditError> {
    let mut files = Vec::new();
    for item in fs::read_dir(dir).map_err(|_| AuditError::Unreadable)? {
        let item = item.map_err(|_| AuditError::Unreadable)?;
        let name = item.file_name();
        let is_log = name.to_str().is_some_and(|name| {
            name == "audit.jsonl"
                || name
                    .strip_prefix("audit-")
                    .and_then(|rest| rest.strip_suffix(".jsonl"))
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()))
        });
        if is_log {
            files.push(item.path());
        }
    }
    files.sort();
    Ok(files)
}

fn event_name(event: &AuditEvent) -> &'static str {
    match event {
        AuditEvent::Start(_) => "start",
        AuditEvent::Stop(_) => "stop",
        AuditEvent::Pair(_) => "pair",
        AuditEvent::Revoke(_) => "revoke",
        AuditEvent::Rotate(_) => "rotate",
        AuditEvent::Delivered(_) => "delivered",
        AuditEvent::Relay(_) => "relay",
        AuditEvent::Consent(_) => "consent",
        AuditEvent::Refused(_) => "refused",
    }
}

/// Appends every line of `path` to `entries`.
fn read_file(path: &Path, entries: &mut Vec<Entry>) -> Result<(), AuditError> {
    let mut reader = BufReader::new(File::open(path).map_err(|_| AuditError::Unreadable)?);
    let limit = u64::try_from(MAX_LINE_BYTES + 1).map_err(|_| AuditError::Malformed)?;
    loop {
        let mut line = Vec::new();
        let read = (&mut reader)
            .take(limit)
            .read_until(b'\n', &mut line)
            .map_err(|_| AuditError::Unreadable)?;
        if read == 0 {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
        }
        if line.len() > MAX_LINE_BYTES {
            return Err(AuditError::Malformed);
        }
        let parsed: AuditLine = proto::from_slice(&line).map_err(|_| AuditError::Malformed)?;
        if parsed.v != 1 {
            return Err(AuditError::Malformed);
        }
        entries.push(Entry {
            seq: parsed.seq,
            event: event_name(&parsed.event).to_owned(),
            prev: parsed.prev,
            raw: line,
        });
    }
}

/// Reads the entries with `from <= seq <= to` from `audit.jsonl` and the
/// rotated `audit-<n>.jsonl` files in `dir`, in order. Every `seq` of the
/// range must be there; `to` of [`u64::MAX`] means up to the last line.
///
/// # Errors
/// [`AuditError`] when a file is unreadable, a line does not parse, two lines
/// share a `seq` or a `seq` of the range is absent.
pub fn read(dir: &Path, from: u64, to: u64) -> Result<Vec<Entry>, AuditError> {
    // shortcut: parses every line of every file, so a 64 MiB log costs a full scan; index the seq ranges per file when that shows.
    let mut all = Vec::new();
    for path in log_files(dir)? {
        read_file(&path, &mut all)?;
    }
    all.sort_by_key(|entry| entry.seq);
    let repeated = all.windows(2).find_map(|pair| match pair {
        [first, second] if first.seq == second.seq => Some(first.seq),
        _ => None,
    });
    if let Some(seq) = repeated {
        return Err(AuditError::Duplicate(seq));
    }
    let from = from.max(1);
    let wanted: Vec<Entry> = all
        .into_iter()
        .filter(|entry| entry.seq >= from && entry.seq <= to)
        .collect();
    let mut expected = from;
    for entry in &wanted {
        if entry.seq != expected {
            return Err(AuditError::Missing(expected));
        }
        expected += 1;
    }
    if to != u64::MAX && expected <= to {
        return Err(AuditError::Missing(expected));
    }
    Ok(wanted)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

/// Checks that `entries` are contiguous in `seq` and that each `prev` is the
/// hash of the line before it, the first of them against `prev_head`.
/// Returns the hash of the last line, or `prev_head` when there are none.
///
/// # Errors
/// [`AuditError::Broken`] naming the first line where the chain breaks.
pub fn check_links(prev_head: &str, entries: &[Entry]) -> Result<String, AuditError> {
    let mut head = prev_head.to_owned();
    let mut last_seq = None;
    for entry in entries {
        let in_order = last_seq.is_none_or(|last: u64| last.checked_add(1) == Some(entry.seq));
        if !in_order || entry.prev != head {
            return Err(AuditError::Broken(entry.seq));
        }
        head = sha256_hex(&entry.raw);
        last_seq = Some(entry.seq);
    }
    Ok(head)
}
