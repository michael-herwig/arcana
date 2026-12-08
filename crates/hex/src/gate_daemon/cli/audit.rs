//! `audit verify`: the log's chain, its recorded head, a witnessed head and
//! the consent receipts a repository holds. It reads files and needs no
//! daemon.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::gate::audit::{self as gate_audit, AuditError, Entry, FIRST_PREV};
use crate::gate::envelope::MAX_BYTES;
use crate::gate::invocation;
use crate::gate::proto::{self, AuditEvent, AuditHead, AuditLine, Delivery};
use crate::paths;
use clap::Args;
use serde_json::json;

use super::home::{Home, sha256_hex, state_failure};
use super::report::{Done, Failure, Hint};

/// A head a session saw earlier: the position of a line and its hash.
#[derive(Debug, Clone)]
pub(super) struct Witness {
    seq: u64,
    head: String,
}

fn witness(text: &str) -> Result<Witness, String> {
    let bad =
        || "a witness is <seq>:<head>: a line number and the 64 hex digits of its hash".to_owned();
    let (seq, head) = text.split_once(':').ok_or_else(bad)?;
    let seq: u64 = seq.parse().ok().filter(|seq| *seq >= 1).ok_or_else(bad)?;
    let hash = head.len() == 64 && head.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if hash {
        Ok(Witness {
            seq,
            head: head.to_owned(),
        })
    } else {
        Err(bad())
    }
}

/// Arguments of `audit verify`.
#[derive(Debug, Args)]
pub(super) struct Verify {
    /// Compare each consent entry with the receipt this repository holds.
    #[arg(long, value_name = "PATH")]
    repo: Option<PathBuf>,
    /// A line number and hash a session saw earlier, as `<seq>:<head>`.
    #[arg(long, value_name = "SEQ:HEAD", value_parser = witness)]
    witness: Option<Witness>,
}

fn finding(class: &'static str, message: impl Into<String>) -> Failure {
    Failure::refused(class, message).hinted(Hint::help(format!(
        "keep a copy of the audit log before the next start; `{} audit verify --witness <seq>:<head>` checks it against a head seen earlier",
        invocation::prefix()
    )))
}

/// A log the reader cannot follow is a log whose chain does not hold, except
/// when it cannot be read at all.
fn read_failure(home: &Home, error: AuditError) -> Failure {
    match error {
        AuditError::Unreadable if !home.dirs().state().is_dir() => {
            Failure::unavailable("there is no audit log yet: the daemon has not run")
        }
        AuditError::Unreadable => {
            Failure::environment("state_unusable", error.to_string()).hinted(Hint::help(format!(
                "fix the state directory's permissions, then run `{} audit verify`",
                invocation::prefix()
            )))
        }
        other => finding("audit_fork", other.to_string()),
    }
}

pub(super) fn run(home: &Home, args: &Verify) -> Result<Done, Failure> {
    let entries = gate_audit::read(home.dirs().state(), 1, u64::MAX)
        .map_err(|error| read_failure(home, error))?;
    let head = gate_audit::check_links(FIRST_PREV, &entries)
        .map_err(|error| finding("audit_fork", error.to_string()))?;
    let last = entries.last().map_or(0, |entry| entry.seq);
    if let Some(seen) = &args.witness {
        check_witness(&entries, last, seen)?;
    }
    check_recorded_head(home, &entries, last)?;
    let receipts = match &args.repo {
        Some(repo) => check_receipts(&entries, repo)?,
        None => 0,
    };
    let text = format!("the audit log is intact: line {last}, head {head}\n");
    Ok(Done::new(
        text,
        json!({"seq": last, "head": head, "receipts": receipts}),
    ))
}

fn line_at(entries: &[Entry], seq: u64) -> Option<&Entry> {
    entries.iter().find(|entry| entry.seq == seq)
}

/// A witnessed line the log no longer holds: cut off below it is a rewind,
/// a different line at that position is a fork.
fn check_witness(entries: &[Entry], last: u64, seen: &Witness) -> Result<(), Failure> {
    if seen.seq > last {
        return Err(finding(
            "audit_rewind",
            format!(
                "the log ends at line {last}, before the witnessed line {}",
                seen.seq
            ),
        ));
    }
    match line_at(entries, seen.seq) {
        Some(entry) if sha256_hex(&entry.raw) == seen.head => Ok(()),
        _ => Err(finding(
            "audit_fork",
            format!("line {} is not the line that was witnessed", seen.seq),
        )),
    }
}

/// `audit.head` is what the last drain recorded: a log that ends before it,
/// or holds another line at its position, was cut back or rewritten.
fn check_recorded_head(home: &Home, entries: &[Entry], last: u64) -> Result<(), Failure> {
    let path = home.dirs().state().join("audit.head");
    let recorded: AuditHead = match paths::read_private(&path, 4096) {
        Ok(bytes) => proto::from_slice(&bytes).map_err(|error| {
            Failure::environment("state_unusable", format!("audit.head: {error}"))
        })?,
        Err(_) if !path.exists() => return Ok(()),
        Err(error) => return Err(state_failure(&error)),
    };
    if recorded.seq > last {
        return Err(finding(
            "audit_rewind",
            format!(
                "audit.head recorded line {} but the log ends at line {last}",
                recorded.seq
            ),
        ));
    }
    match line_at(entries, recorded.seq) {
        Some(entry) if sha256_hex(&entry.raw) == recorded.head => Ok(()),
        _ => Err(finding(
            "audit_rewind",
            format!("line {} is not the line audit.head recorded", recorded.seq),
        )),
    }
}

/// The receipt file of a consent record.
fn receipt_path(common: &Path, record: &str) -> Option<PathBuf> {
    let safe = !record.is_empty()
        && record
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    safe.then(|| {
        common
            .join("hex")
            .join("consent")
            .join(format!("{record}.json"))
    })
}

/// Each consent entry against the receipt stored for it. Returns how many
/// receipts were compared.
fn check_receipts(entries: &[Entry], repo: &Path) -> Result<usize, Failure> {
    let common = crate::rundir::common_dir(repo).map_err(|error| {
        Failure::usage(format!(
            "{} is not a usable repository: {error}",
            repo.display()
        ))
    })?;
    let mut delivered: BTreeMap<String, Delivery> = BTreeMap::new();
    let mut consents = Vec::new();
    for entry in entries {
        let Ok(line) = proto::from_slice::<AuditLine>(&entry.raw) else {
            return Err(finding(
                "audit_fork",
                format!("line {} does not parse", entry.seq),
            ));
        };
        match line.event {
            AuditEvent::Consent(consent) => consents.push((entry.seq, consent)),
            AuditEvent::Delivered(done) => {
                delivered.insert(done.reference, done.outcome);
            }
            _ => {}
        }
    }
    let mut compared = 0;
    for (seq, consent) in consents {
        let record = consent.record_id;
        let path = receipt_path(&common, &record).ok_or_else(|| {
            finding(
                "envelope_mismatch",
                format!("line {seq} names the record {record:?}, which is no receipt name"),
            )
        })?;
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if delivered.get(&record) == Some(&Delivery::Applied) {
                    return Err(finding(
                        "envelope_missing",
                        format!("the receipt of the applied consent {record} is not stored"),
                    ));
                }
            }
            Err(error) => {
                return Err(finding(
                    "envelope_mismatch",
                    format!("the receipt of {record} cannot be read: {error}"),
                ));
            }
            Ok(_) => {
                let bytes = paths::read_private(&path, MAX_BYTES + 1).map_err(|error| {
                    finding(
                        "envelope_mismatch",
                        format!("the receipt of {record} cannot be read: {error}"),
                    )
                })?;
                if sha256_hex(&bytes) != consent.envelope_sha256 {
                    return Err(finding(
                        "envelope_mismatch",
                        format!(
                            "the stored receipt of {record} is not the envelope line {seq} logged"
                        ),
                    ));
                }
                compared += 1;
            }
        }
    }
    Ok(compared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_witness_is_a_line_number_and_a_64_digit_hash() {
        let good = format!("3:{}", "a".repeat(64));
        assert_eq!(witness(&good).map(|w| w.seq), Ok(3));
        for bad in [
            "nope",
            "x:y",
            "0:aa",
            &format!("0:{}", "a".repeat(64)),
            &format!("1:{}", "A".repeat(64)),
        ] {
            assert!(witness(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_receipt_name_is_one_path_component() {
        let common = Path::new("/c");
        assert!(receipt_path(common, "rec-1").is_some());
        for bad in ["", "../x", "a/b", "a.json"] {
            assert!(receipt_path(common, bad).is_none(), "{bad:?}");
        }
    }
}
