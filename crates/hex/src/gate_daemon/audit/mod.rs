//! The daemon's side of the audit log: the chained lines it appends before
//! the act they record leaves it.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::gate::proto::{self, AuditHead};
use crate::paths::{self, PathsError};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::gate_daemon::sign::is_not_found;
use crate::gate_daemon::state::{AuditLog, HandleError, Receipt, Signer};

/// A file continues in the next one once it holds this many bytes.
pub const ROTATE_BYTES: u64 = 64 * 1024 * 1024;

/// The longest line, without its newline.
pub const MAX_LINE: usize = 64 * 1024;

/// The `prev` of the first line: 64 zeros.
const FIRST_PREV: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Names the chain owns: a caller's field never takes one.
const RESERVED: [&str; 5] = ["v", "seq", "ts", "event", "prev"];

/// Settings of a [`Log`]; the default is what the daemon runs with.
#[derive(Debug, Clone)]
pub struct Options {
    /// A file that holds this many bytes is closed and the next line opens
    /// `audit-<n>.jsonl`. A test lowers it.
    pub rotate_bytes: u64,
    /// Counts each line's `fsync` once it has succeeded. A test reads it.
    pub sync_counter: Option<Arc<AtomicU64>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            rotate_bytes: ROTATE_BYTES,
            sync_counter: None,
        }
    }
}

/// Why the log could not be opened or written.
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    /// The log is behind what `audit.head` recorded at the last drain: the
    /// file was cut back or a line was rewritten.
    #[error("the audit log was rewound: {0}")]
    Rewind(String),
    /// A state path failed its checks or an operating-system call.
    #[error(transparent)]
    Paths(#[from] PathsError),
    /// A file operation outside the state-path checks failed.
    #[error("{}: {source}", path.display())]
    Io {
        /// The path involved.
        path: PathBuf,
        /// The operating-system error.
        source: io::Error,
    },
    /// A log or head file holds what the record forbids.
    #[error("{}: {why}", path.display())]
    Unusable {
        /// The path involved.
        path: PathBuf,
        /// What is wrong with it.
        why: String,
    },
}

impl AuditError {
    /// The reason the daemon exits 3 with: `audit_rewind` for a rewound log,
    /// `state_unusable` for everything else.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::Rewind(_) => "audit_rewind",
            _ => "state_unusable",
        }
    }

    fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }

    fn unusable(path: &Path, why: impl Into<String>) -> Self {
        Self::Unusable {
            path: path.to_owned(),
            why: why.into(),
        }
    }
}

/// The open log: one writer, one lock, one chain across every file.
pub struct Log {
    dir: PathBuf,
    signer: Arc<dyn Signer>,
    options: Options,
    inner: Mutex<Inner>,
}

struct Inner {
    file: File,
    /// The number of the open file: 0 is `audit.jsonl`.
    index: u64,
    /// Bytes in the open file.
    size: u64,
    /// The last line's position; 0 on an empty log.
    seq: u64,
    /// SHA-256 hex of the last line, 64 zeros on an empty log.
    head: String,
    /// A write or sync failed: the file's state is unknown and nothing more is appended.
    broken: bool,
}

/// The `seq` of a line; every other field is skipped.
#[derive(Deserialize)]
struct SeqOnly {
    seq: u64,
}

impl Log {
    /// Opens the log in `dir` (`<S>`): finds the last line across `audit.jsonl`
    /// and `audit-<n>.jsonl`, and checks it against `audit.head`.
    ///
    /// # Errors
    /// [`AuditError::Rewind`] when the log ends before the head's `seq` or
    /// the line at that `seq` hashes differently; another [`AuditError`] when
    /// a file is refused, unreadable, ends in a torn line or does not parse.
    pub fn open(dir: &Path, signer: Arc<dyn Signer>, options: Options) -> Result<Self, AuditError> {
        let files = list_files(dir)?;
        let head = read_head(dir)?;
        let limit = usize::try_from(options.rotate_bytes.saturating_add(MAX_LINE as u64 + 1))
            .unwrap_or(usize::MAX);
        let tail = check_against_head(&files, head.as_ref(), limit)?;
        let index = files.last().map_or(0, |(n, _)| *n);
        let file = open_file(dir, index)?;
        let size = file
            .metadata()
            .map_err(|error| AuditError::io(&file_path(dir, index), error))?
            .len();
        if files.is_empty() {
            sync_dir(dir)?;
        }
        let (seq, head) = tail.unwrap_or_else(|| (0, FIRST_PREV.to_owned()));
        Ok(Self {
            dir: dir.to_owned(),
            signer,
            options,
            inner: Mutex::new(Inner {
                file,
                index,
                size,
                seq,
                head,
                broken: false,
            }),
        })
    }

    /// Whether no line was ever written to the log.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().seq == 0
    }

    /// Writes `{seq, head}` to `audit.head`: what the next start checks the
    /// log against. An empty log writes nothing.
    ///
    /// # Errors
    /// [`AuditError`] when the file cannot be written.
    pub fn drain(&self) -> Result<(), AuditError> {
        let (seq, head) = {
            let inner = self.lock();
            (inner.seq, inner.head.clone())
        };
        if seq == 0 {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&AuditHead { seq, head })
            .map_err(|error| AuditError::unusable(&self.dir, error.to_string()))?;
        paths::write_private(&self.dir.join("audit.head"), &bytes)?;
        Ok(())
    }

    /// Signs a body and appends its entry under one lock: `build` gets the
    /// `seq` and `prev` the line will carry, so the signed body can name its
    /// own position. The entry stores `envelope_sha256`, never the envelope.
    ///
    /// # Errors
    /// [`HandleError`] when the type is not signable, the key is missing, the
    /// field names clash with the chain's or the line cannot be written and
    /// synced. No `seq` is used up by a failure before the write.
    pub fn sign_and_append(
        &self,
        payload_type: &str,
        build: impl FnOnce(u64, &str) -> Value,
        event: &str,
        fields: Value,
    ) -> Result<(Vec<u8>, Receipt), HandleError> {
        let mut inner = self.lock();
        check_open(&inner)?;
        let body = serde_json::to_vec(&build(inner.seq + 1, &inner.head))
            .map_err(|error| HandleError(error.to_string()))?;
        let envelope = self.signer.sign(payload_type, &body)?;
        let hash = sha256_hex(&envelope);
        let receipt = self.write_line(&mut inner, event, fields, Some(&hash))?;
        Ok((envelope, receipt))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic under the lock leaves `Inner` as the last complete write left it.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Builds, writes and syncs one line; `inner` moves on only when the
    /// sync has succeeded.
    fn write_line(
        &self,
        inner: &mut Inner,
        event: &str,
        fields: Value,
        envelope_sha256: Option<&str>,
    ) -> Result<Receipt, HandleError> {
        let seq = inner.seq + 1;
        let line = build_line(seq, event, fields, envelope_sha256, &inner.head)?;
        if inner.size >= self.options.rotate_bytes {
            self.rotate(inner)?;
        }
        let mut bytes = line.clone();
        bytes.push(b'\n');
        // After a failed write or fsync the file's content is unknown and the
        // fsync is not retried: every later append refuses.
        if let Err(error) = inner
            .file
            .write_all(&bytes)
            .and_then(|()| inner.file.sync_all())
        {
            inner.broken = true;
            return Err(HandleError(format!(
                "the audit log cannot be written: {error}"
            )));
        }
        if let Some(counter) = &self.options.sync_counter {
            counter.fetch_add(1, Ordering::SeqCst);
        }
        inner.size += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        inner.seq = seq;
        inner.head = sha256_hex(&line);
        Ok(Receipt {
            seq,
            head: inner.head.clone(),
        })
    }

    /// Closes the open file and continues in the next numbered one.
    fn rotate(&self, inner: &mut Inner) -> Result<(), HandleError> {
        let index = inner.index + 1;
        let opened =
            open_file(&self.dir, index).and_then(|file| sync_dir(&self.dir).map(|()| file));
        match opened {
            Ok(file) => {
                inner.file = file;
                inner.index = index;
                inner.size = 0;
                Ok(())
            }
            Err(error) => {
                inner.broken = true;
                Err(HandleError(error.to_string()))
            }
        }
    }
}

impl std::fmt::Debug for Log {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Log")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl AuditLog for Log {
    fn append(&self, event: &str, fields: Value) -> Result<Receipt, HandleError> {
        let mut inner = self.lock();
        check_open(&inner)?;
        self.write_line(&mut inner, event, fields, None)
    }
}

fn check_open(inner: &Inner) -> Result<(), HandleError> {
    if inner.broken {
        return Err(HandleError(
            "the audit log failed earlier and takes no more lines".to_owned(),
        ));
    }
    Ok(())
}

/// `{v: 1, seq, ts, event, ...fields, prev}` as compact JSON.
fn build_line(
    seq: u64,
    event: &str,
    fields: Value,
    envelope_sha256: Option<&str>,
    prev: &str,
) -> Result<Vec<u8>, HandleError> {
    let extra = match fields {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        _ => return Err(HandleError("audit fields are not an object".to_owned())),
    };
    let reserved = |key: &str| {
        RESERVED.contains(&key) || (envelope_sha256.is_some() && key == "envelope_sha256")
    };
    if let Some(key) = extra.keys().find(|key| reserved(key)) {
        return Err(HandleError(format!(
            "the audit field `{key}` belongs to the chain"
        )));
    }
    let mut line = Map::new();
    line.insert("v".to_owned(), json!(1));
    line.insert("seq".to_owned(), json!(seq));
    line.insert("ts".to_owned(), json!(crate::ulid::now_ms()));
    line.insert("event".to_owned(), json!(event));
    line.extend(extra);
    if let Some(hash) = envelope_sha256 {
        line.insert("envelope_sha256".to_owned(), json!(hash));
    }
    line.insert("prev".to_owned(), json!(prev));
    let bytes =
        serde_json::to_vec(&Value::Object(line)).map_err(|error| HandleError(error.to_string()))?;
    if bytes.len() > MAX_LINE {
        return Err(HandleError(format!(
            "the audit line is {} bytes, over the {MAX_LINE} limit",
            bytes.len()
        )));
    }
    Ok(bytes)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

fn file_path(dir: &Path, index: u64) -> PathBuf {
    if index == 0 {
        dir.join("audit.jsonl")
    } else {
        dir.join(format!("audit-{index}.jsonl"))
    }
}

fn open_file(dir: &Path, index: u64) -> Result<File, AuditError> {
    Ok(paths::open_append(&file_path(dir, index))?)
}

/// The log files in `dir`, by number: `audit.jsonl` is 0, `audit-<n>.jsonl` is `n`.
fn list_files(dir: &Path) -> Result<Vec<(u64, PathBuf)>, AuditError> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|error| AuditError::io(dir, error))? {
        let entry = entry.map_err(|error| AuditError::io(dir, error))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let index = if name == "audit.jsonl" {
            Some(0)
        } else {
            name.strip_prefix("audit-")
                .and_then(|rest| rest.strip_suffix(".jsonl"))
                .and_then(|digits| digits.parse::<u64>().ok())
                .filter(|n| *n > 0)
        };
        if let Some(index) = index {
            files.push((index, entry.path()));
        }
    }
    files.sort();
    Ok(files)
}

fn read_head(dir: &Path) -> Result<Option<AuditHead>, AuditError> {
    let path = dir.join("audit.head");
    match paths::read_private(&path, 4096) {
        Ok(bytes) => proto::from_slice(&bytes)
            .map(Some)
            .map_err(|error| AuditError::unusable(&path, error.to_string())),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The last line's `(seq, hash)`, after checking `head` against the log. Reads
/// from the newest file back until both the last line and the line at the
/// head's `seq` are found.
fn check_against_head(
    files: &[(u64, PathBuf)],
    head: Option<&AuditHead>,
    limit: usize,
) -> Result<Option<(u64, String)>, AuditError> {
    let mut tail: Option<(u64, String)> = None;
    for (_, path) in files.iter().rev() {
        let bytes = paths::read_private(path, limit)?;
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            return Err(AuditError::unusable(path, "it ends in a torn line"));
        }
        let lines: Vec<&[u8]> = bytes
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
            .collect();
        let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
            continue;
        };
        let first_seq = seq_of(path, first)?;
        if tail.is_none() {
            tail = Some((seq_of(path, last)?, sha256_hex(last)));
        }
        let Some(head) = head else {
            break;
        };
        if head.seq < first_seq {
            continue;
        }
        let at = usize::try_from(head.seq - first_seq).unwrap_or(usize::MAX);
        return match lines.get(at) {
            Some(line) if sha256_hex(line) == head.head => Ok(tail),
            Some(_) => Err(AuditError::Rewind(format!(
                "the line at seq {} is not the one audit.head recorded",
                head.seq
            ))),
            None => Err(rewind_short(head, tail.as_ref())),
        };
    }
    match head {
        Some(head) if head.seq > 0 => Err(rewind_short(head, tail.as_ref())),
        _ => Ok(tail),
    }
}

fn rewind_short(head: &AuditHead, tail: Option<&(u64, String)>) -> AuditError {
    AuditError::Rewind(format!(
        "audit.head recorded seq {} but the log ends at seq {}",
        head.seq,
        tail.map_or(0, |(seq, _)| *seq)
    ))
}

fn seq_of(path: &Path, line: &[u8]) -> Result<u64, AuditError> {
    serde_json::from_slice::<SeqOnly>(line)
        .map(|parsed| parsed.seq)
        .map_err(|error| AuditError::unusable(path, format!("a line does not parse: {error}")))
}

/// Makes a created file's directory entry durable.
#[cfg(unix)]
fn sync_dir(dir: &Path) -> Result<(), AuditError> {
    File::open(dir)
        .and_then(|handle| handle.sync_all())
        .map_err(|error| AuditError::io(dir, error))
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) -> Result<(), AuditError> {
    Ok(())
}

/// No log is open: the state before the audit file is read.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAudit;

impl AuditLog for NoAudit {
    fn append(&self, _event: &str, _fields: Value) -> Result<Receipt, HandleError> {
        Err(HandleError("the gate has no audit log open".to_owned()))
    }
}
