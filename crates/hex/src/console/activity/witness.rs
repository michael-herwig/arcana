//! The turn witness: the human's prompts and answers, for the review that
//! needs them. The text lives only in these files, never in the ring, a log
//! or an event.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::console::error::Error;
use crate::console::runfiles::{self, RunFileError};
use crate::console::{now_rfc3339, paths};

/// Characters of text one witness file keeps.
const MAX_CHARS: usize = 4_000;
/// How long a witness file stays.
pub(crate) const KEEP: Duration = Duration::from_hours(7 * 24);

/// Openings of the wrappers a client puts around turns it submits without the
/// human (task results, reminders, slash commands, other sessions' messages).
/// A deny list of known machine turns, no proof of a human: a client that
/// sends a machine turn without one of these is not caught here.
const MACHINE_TURN_TAGS: [&str; 8] = [
    "<task-notification",
    "<system-reminder",
    "<local-command-caveat",
    "<local-command-stdout",
    "<command-name",
    "<command-message",
    "<cross-session-message",
    // A guess at a wrapper not seen in this client yet; harmless if it never appears.
    "<teammate-message",
];

/// True when a submitted prompt carries a wrapper of a machine-made turn: the single wrapper list for writer and checker.
pub(crate) fn is_machine_turn(prompt: &str) -> bool {
    MACHINE_TURN_TAGS.iter().any(|tag| prompt.contains(tag))
        || prompt
            .lines()
            .any(|line| line.trim_start().starts_with("[SYSTEM NOTIFICATION"))
}

/// File mode of a witness file.
#[cfg(unix)]
const FILE_MODE: u32 = 0o600;

/// The witness directory, created private when missing. A link or a file in
/// its place is refused: a write or a sweep would reach outside the directory.
fn plain_dir(dir: &Path) -> Result<(), Error> {
    let is_plain = |dir: &Path| fs::symlink_metadata(dir).map(|meta| meta.is_dir());
    let refused = || Error::policy(format!("{} is not a plain directory", dir.display()));
    match is_plain(dir) {
        Ok(false) => return Err(refused()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(RunFileError::from(error).into());
        }
        _ => {}
    }
    runfiles::ensure_dir(dir)?;
    if is_plain(dir).unwrap_or(false) {
        Ok(())
    } else {
        Err(refused())
    }
}

/// The file name of a turn with a non-empty `id`: one name per session, kind
/// and id, so a repeat finds the file there. The NUL cannot occur in a session
/// id or a kind, so the parts cannot run into each other.
fn turn_name(session_id: &str, kind: &str, id: &str) -> String {
    let digest = Sha256::digest([session_id, "\0", kind, "\0", id].concat());
    let hex = digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    });
    format!("{hex}.json")
}

/// Writes one witness file (0600) for `kind` (`prompt` or `answer`), unless
/// the session already has one for this `kind` and a non-empty `id`: the
/// first turn stays, with its `at`. An empty `id` is written every time.
///
/// # Errors
/// An I/O or mode error, or a witness directory that is a link.
pub(super) fn write(
    common_dir: &Path,
    session_id: &str,
    kind: &str,
    id: &str,
    text: &str,
) -> Result<(), Error> {
    let text: String = text.chars().take(MAX_CHARS).collect();
    let record = json!({
        "schema_version": 1,
        "session_id": session_id,
        "kind": kind,
        "id": id,
        "at": now_rfc3339(),
        "text": text,
    });
    let dir = paths::witness_dir(common_dir);
    plain_dir(&dir)?;
    let name = if id.is_empty() {
        format!("{}.json", ulid::Ulid::generate())
    } else {
        turn_name(session_id, kind, id)
    };
    let path = dir.join(name);
    let mut bytes =
        serde_json::to_vec(&record).map_err(|error| Error::internal(error.to_string()))?;
    bytes.push(b'\n');
    let mut options = fs::OpenOptions::new();
    // `create_new` is `O_EXCL`: an existing name, a link included, is never opened or followed.
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, FILE_MODE);
    let mut file = match options.open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        Err(error) => return Err(RunFileError::from(error).into()),
    };
    let stored = file.write_all(&bytes).and_then(|()| file.sync_all());
    if let Err(error) = stored {
        // A torn file would keep the turn from ever being witnessed: its name stays taken.
        let _ = fs::remove_file(&path);
        return Err(RunFileError::from(error).into());
    }
    Ok(())
}

/// Removes witness files older than 7 days; a file it cannot judge stays.
pub(super) fn prune(common_dir: &Path) {
    prune_at(&paths::witness_dir(common_dir), SystemTime::now());
}

fn prune_at(dir: &Path, now: SystemTime) {
    // Through a link the sweep would delete files that are not witness files.
    if !fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .ok()
            .filter(|meta| !meta.is_dir())
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > KEEP);
        if old && let Err(error) = runfiles::remove(&entry.path()) {
            tracing::warn!(%error, "a stale witness file stayed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_age(path: &Path, now: SystemTime, days: u64) {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap_or_else(|error| panic!("{error}"));
        file.set_modified(now - Duration::from_hours(24 * days))
            .unwrap_or_else(|error| panic!("{error}"));
    }

    #[test]
    fn the_sweep_judges_age_by_the_clock_it_is_given() {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let now = SystemTime::now();
        let [old, recent] = ["old.json", "recent.json"].map(|name| dir.path().join(name));
        for (path, days) in [(&old, 8), (&recent, 6)] {
            fs::write(path, "{}").unwrap_or_else(|error| panic!("{error}"));
            set_age(path, now, days);
        }
        prune_at(dir.path(), now);
        assert!(!old.exists() && recent.exists());
        prune_at(dir.path(), now + Duration::from_hours(24 * 2));
        assert!(
            !recent.exists(),
            "two days later the recent file is over 7 days old"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_sweep_skips_a_linked_directory() {
        let outside = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let stale = outside.path().join("stale.json");
        fs::write(&stale, "{}").unwrap_or_else(|error| panic!("{error}"));
        let now = SystemTime::now();
        set_age(&stale, now, 9);
        let home = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
        let link = home.path().join("witness");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap_or_else(|error| panic!("{error}"));
        prune_at(&link, now);
        assert!(stale.exists());
    }
}
