//! The key the daemon signs with, and the handle that replaces it while the
//! daemon runs: `key reset` and the trust and audit figures of `status`.

use std::fs::{self, File};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::gate::proto::{AuditHead, GateFile, RotateEntry, TrustRecordKind};
use crate::gate::trust;
use crate::paths::Dirs;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::run::{key_of, write_gate_file};
use crate::gate_daemon::audit::{self, MAX_LINE};
use crate::gate_daemon::control::{KeyAdmin, KeyError, KeyReset, TrustStatus};
use crate::gate_daemon::sign::{self, Keyring, SignError};
use crate::gate_daemon::state::{AuditLog, HandleError, Signer};

/// The signing key behind the audit log, which opens before the key is read.
/// A reset swaps it while requests are being signed.
#[derive(Default)]
pub(super) struct Late(RwLock<Option<Arc<Keyring>>>);

impl Late {
    /// Serves `key` from now on.
    pub(super) fn set(&self, key: Keyring) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(key));
    }

    fn current(&self) -> Option<Arc<Keyring>> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Signer for Late {
    fn kid(&self) -> Option<String> {
        self.current().and_then(|key| key.kid())
    }

    fn sign(&self, payload_type: &str, body: &[u8]) -> Result<Vec<u8>, HandleError> {
        match self.current() {
            Some(key) => key.sign(payload_type, body),
            None => Err(HandleError("the gate has no signing key".to_owned())),
        }
    }
}

/// The daemon's key, trust file, pin and audit log as the control routes use them.
pub(super) struct DaemonKeys {
    dirs: &'static Dirs,
    late: Arc<Late>,
    log: Arc<audit::Log>,
    gate_path: PathBuf,
    // Two resets at once would both read the same trust file and write over each other.
    resetting: Mutex<()>,
}

impl DaemonKeys {
    pub(super) const fn new(
        dirs: &'static Dirs,
        late: Arc<Late>,
        log: Arc<audit::Log>,
        gate_path: PathBuf,
    ) -> Self {
        Self {
            dirs,
            late,
            log,
            gate_path,
            resetting: Mutex::new(()),
        }
    }

    /// Writes the new kid into `gate.json`: `start` checks the daemon's
    /// `hello` against it, so a stale one makes every later start refuse a
    /// healthy daemon. A failure is logged only: the key is already replaced
    /// and the upkeep tick writes the file again from the served signer.
    fn follow_kid(&self, kid: &str) {
        let written = fs::read(&self.gate_path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| {
                crate::gate::proto::from_slice::<GateFile>(&bytes)
                    .map_err(|error| error.to_string())
            })
            .and_then(|file| {
                let kid = Some(kid.to_owned());
                let file = GateFile {
                    key: key_of(kid.as_ref()),
                    kid,
                    ..file
                };
                write_gate_file(&self.gate_path, &file).map_err(|error| error.to_string())
            });
        if let Err(error) = written {
            tracing::warn!(%error, "gate.json was not updated with the new kid");
        }
    }

    fn trust_path(&self) -> PathBuf {
        self.dirs.state().join("trust.json")
    }

    fn pin_path(&self) -> PathBuf {
        self.dirs.config().join("gate-pin.json")
    }
}

impl KeyAdmin for DaemonKeys {
    fn reset(&self, confirm: &str) -> Result<KeyReset, KeyError> {
        let _one_at_a_time = self
            .resetting
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let keyring = sign::reset(self.dirs, confirm).map_err(|error| match error {
            SignError::Confirm => KeyError::Confirm,
            other => KeyError::Unavailable(other.to_string()),
        })?;
        let kid = keyring
            .kid()
            .ok_or_else(|| KeyError::Unavailable("the new key has no id".to_owned()))?;
        // The files already name the new key, so the served signer follows before anything else is signed.
        self.late.set(keyring);
        self.follow_kid(&kid);
        let trust_seq = trust::load_trust(&self.trust_path())
            .map_err(|error| {
                KeyError::Unavailable(format!("the trust file after a reset: {error}"))
            })?
            .seq;
        let entry = RotateEntry {
            kind: TrustRecordKind::Reset,
            kid: kid.clone(),
            prev: Some(confirm.to_owned()),
            trust_seq,
        };
        let fields = serde_json::to_value(&entry)
            .map_err(|error| KeyError::Unavailable(error.to_string()))?;
        self.log.append("rotate", fields).map_err(|error| {
            KeyError::Unavailable(format!(
                "the key was replaced but its audit entry was not written: {error}"
            ))
        })?;
        Ok(KeyReset {
            old_kid: confirm.to_owned(),
            kid,
            trust_seq,
        })
    }

    fn status(&self) -> TrustStatus {
        // A figure the files cannot give is left out of `status`; the daemon refuses to start on a file it cannot use.
        TrustStatus {
            trust_seq: trust::load_trust(&self.trust_path())
                .ok()
                .map(|trust| trust.seq),
            pin_kid: trust::load_pin(&self.pin_path()).ok().map(|pin| pin.kid),
            audit: audit_head(self.dirs.state()),
        }
    }
}

/// The last line of the newest audit file that has one: its `seq` and the
/// SHA-256 of its bytes, which is what `audit.head` records at a drain.
/// `audit::Log` keeps the same pair but offers no way to read it.
pub(super) fn audit_head(dir: &Path) -> Option<AuditHead> {
    let mut files: Vec<(u64, PathBuf)> = fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let index = if name == "audit.jsonl" {
                0
            } else {
                name.strip_prefix("audit-")?
                    .strip_suffix(".jsonl")?
                    .parse::<u64>()
                    .ok()?
            };
            Some((index, entry.path()))
        })
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    files.iter().find_map(|(_, path)| last_line(path))
}

/// The last newline-terminated line of `path`. A line the daemon is writing
/// right now has no newline yet and is not counted.
fn last_line(path: &Path) -> Option<AuditHead> {
    // The log's own file, opened with the path checks at start.
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let want = len.min(MAX_LINE as u64 + 2);
    file.seek(SeekFrom::Start(len - want)).ok()?;
    let mut tail = Vec::with_capacity(usize::try_from(want).ok()?);
    file.take(want).read_to_end(&mut tail).ok()?;
    let end = tail.iter().rposition(|byte| *byte == b'\n')?;
    let complete = tail.get(..end)?;
    let start = complete
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    let line = complete.get(start..)?;
    let seq = serde_json::from_slice::<Value>(line)
        .ok()?
        .get("seq")?
        .as_u64()?;
    Some(AuditHead {
        seq,
        head: sha256_hex(line),
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            // Writing to a String cannot fail.
            write!(text, "{byte:02x}").ok();
            text
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(seq: u64) -> String {
        format!(r#"{{"v":1,"seq":{seq},"event":"x"}}"#)
    }

    #[test]
    fn the_head_is_the_last_complete_line_of_the_newest_file() {
        let dir = tempfile::tempdir().expect("a directory");
        assert_eq!(audit_head(dir.path()), None);

        let write = |name: &str, text: String| {
            fs::write(dir.path().join(name), text).expect("a log file");
        };
        write("audit.jsonl", format!("{}\n{}\n", line(1), line(2)));
        let head = audit_head(dir.path()).expect("a head");
        assert_eq!((head.seq, head.head), (2, sha256_hex(line(2).as_bytes())));

        // A line still being written has no newline and does not count.
        write(
            "audit.jsonl",
            format!("{}\n{}\n{}", line(1), line(2), line(3)),
        );
        assert_eq!(audit_head(dir.path()).expect("a head").seq, 2);

        // The newest file wins, and an empty one defers to the one before it.
        write("audit-1.jsonl", format!("{}\n", line(3)));
        assert_eq!(audit_head(dir.path()).expect("a head").seq, 3);
        write("audit-2.jsonl", String::new());
        assert_eq!(audit_head(dir.path()).expect("a head").seq, 3);
    }

    #[test]
    fn a_line_that_is_not_a_chain_entry_gives_no_head() {
        let dir = tempfile::tempdir().expect("a directory");
        fs::write(dir.path().join("audit.jsonl"), "not json\n").expect("a log file");
        assert_eq!(audit_head(dir.path()), None);
    }
}
