//! The inbox on disk: creation, reading, publishing, and Python-shaped JSON output.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::Die;
use super::entry::{self, MAX_ENTRY};
use super::paths::Paths;
use crate::py::endswith;
use crate::{fsutil, git};

/// One inbox file that did not make it into the entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Skipped {
    pub(super) file: String,
    pub(super) reason: String,
}

/// What `read` found: valid entries by file name, skipped files, malformed names.
#[derive(Debug, Default)]
pub(super) struct Inbox {
    pub(super) entries: Vec<(String, Value)>,
    pub(super) skipped: Vec<Skipped>,
    pub(super) malformed: Vec<String>,
}

pub(super) fn io_die(error: &std::io::Error) -> Die {
    Die::env(format!("{:?}: {error}", error.kind()))
}

/// Creates `<inbox>/{consumed,rejected}` and a `.gitignore` of `*` when none exists.
pub(super) fn ensure_inbox(paths: &Paths) -> Result<(), Die> {
    for sub in ["consumed", "rejected"] {
        std::fs::create_dir_all(paths.inbox.join(sub)).map_err(|e| io_die(&e))?;
    }
    let ignore = paths.inbox.join(".gitignore");
    if ignore.symlink_metadata().is_err() {
        fsutil::atomic_write(&ignore, b"*\n").map_err(|e| io_die(&e))?;
    }
    Ok(())
}

/// Python's `json.dumps(value, indent=2)`: non-ASCII escaped as UTF-16 units.
pub(super) fn dumps(value: &Value) -> String {
    crate::py::json_dumps(value, Some(2))
}

/// The JSON document a verb prints: [`dumps`] and a newline.
pub(super) fn emit(value: &Value) -> String {
    let mut text = dumps(value);
    text.push('\n');
    text
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let ordered: Map<String, Value> = keys
                .into_iter()
                .map(|k| (k.clone(), sorted(&map[k])))
                .collect();
            Value::Object(ordered)
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// `json.dumps(obj, sort_keys=True, indent=2) + "\n"` as bytes.
pub(super) fn dump(value: &Value) -> Vec<u8> {
    emit(&sorted(value)).into_bytes()
}

/// An entry's validation result: the reason it is unusable, else the entry.
pub(super) fn parse_entry(data: &[u8]) -> Result<Value, String> {
    if data.len() > MAX_ENTRY {
        return Err("over 16 KiB".to_owned());
    }
    let parsed = std::str::from_utf8(data)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .ok_or_else(|| "bad JSON".to_owned())?;
    entry::problem(&parsed).map_or(Ok(parsed), Err)
}

/// Every git-tracked path (committed or planted) below the inbox.
pub(super) fn tracked_paths(paths: &Paths) -> BTreeSet<PathBuf> {
    let inbox = paths.inbox.to_string_lossy();
    let listed = git::run(&paths.main, &["ls-files", "-z", "--", inbox.as_ref()]).stdout;
    listed
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(|p| paths.main.join(p))
        .collect()
}

/// Git-tracked file names directly below `dir`.
pub(super) fn tracked_in(tracked: &BTreeSet<PathBuf>, dir: &Path) -> BTreeSet<String> {
    tracked
        .iter()
        .filter(|full| full.parent() == Some(dir))
        .filter_map(|full| full.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

/// Reads and checks one inbox file; a file over the cap is refused on its size, never read whole.
fn read_entry(path: &Path) -> std::io::Result<Result<Value, String>> {
    let cap = MAX_ENTRY as u64;
    if std::fs::metadata(path)?.len() > cap {
        return Ok(Err("over 16 KiB".to_owned()));
    }
    let mut data = Vec::new();
    // A file that grew since the stat still reads at most one byte past the cap.
    std::fs::File::open(path)?
        .take(cap + 1)
        .read_to_end(&mut data)?;
    Ok(parse_entry(&data))
}

/// Valid entries by file name, skipped files with reasons, and malformed names.
///
/// # Errors
/// Exit 3 when a listed file cannot be read.
pub(super) fn read_inbox(paths: &Paths) -> Result<Inbox, Die> {
    read_dir(paths, &paths.inbox)
}

/// [`read_inbox`] for `dir`: the inbox itself or its `consumed/`.
///
/// # Errors
/// Exit 3 when a listed file cannot be read.
pub(super) fn read_dir(paths: &Paths, dir: &Path) -> Result<Inbox, Die> {
    let mut inbox = Inbox::default();
    if !dir.is_dir() {
        return Ok(inbox);
    }
    let tracked = tracked_in(&tracked_paths(paths), dir);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| io_die(&e))?
        .filter_map(|item| item.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    for name in names {
        if !endswith(&name, ".json") || name.starts_with('.') {
            continue;
        }
        let path = dir.join(&name);
        let linked = path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        let outcome = if linked {
            Err("symlink".to_owned())
        } else if !path.is_file() {
            continue;
        } else if tracked.contains(&name) {
            Err("tracked in git (planted)".to_owned())
        } else {
            read_entry(&path).map_err(|e| io_die(&e))?
        };
        match outcome {
            Ok(value) => inbox.entries.push((name, value)),
            Err(reason) => {
                if !reason.starts_with("tracked") && !reason.starts_with("unsupported v") {
                    inbox.malformed.push(name.clone());
                }
                inbox.skipped.push(Skipped { file: name, reason });
            }
        }
    }
    Ok(inbox)
}

/// Publishes `data` as `dir/name` without replacing an existing file; false when `name` exists.
///
/// # Errors
/// The I/O error that kept the file from being written or renamed.
pub(super) fn publish(dir: &Path, name: &str, data: &[u8]) -> std::io::Result<bool> {
    let suffix = rand::random::<[u8; 4]>()
        .map(|b| format!("{b:02x}"))
        .concat();
    let tmp = dir.join(format!(".{name}.{}.{suffix}.tmp", std::process::id()));
    let final_path = dir.join(name);
    write_synced(&tmp, data)?;
    let published = match std::fs::hard_link(&tmp, &final_path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        // No hard links (FUSE, DrvFs): an exists check then a rename; a racing identical writer may win.
        Err(_) if final_path.symlink_metadata().is_ok() => Ok(false),
        Err(_) => std::fs::rename(&tmp, &final_path).map(|()| true),
    };
    if tmp.symlink_metadata().is_ok() {
        let _ = std::fs::remove_file(&tmp);
    }
    if matches!(published, Ok(true)) {
        sync_dir(dir);
    }
    published
}

/// Writes `data` to a new file and flushes it to disk before it can be linked into place.
fn write_synced(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(data)?;
    file.sync_all()
}

/// Flushes the directory entry; a directory that cannot be opened or synced (Windows) is as durable as it gets.
fn sync_dir(dir: &Path) {
    if let Ok(handle) = std::fs::File::open(dir) {
        let _ = handle.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn dumps_escapes_non_ascii_like_python() {
        let text = dumps(&json!({"w": "caf\u{e9} \u{1f600}"}));
        assert_eq!(text, "{\n  \"w\": \"caf\\u00e9 \\ud83d\\ude00\"\n}");
    }

    #[test]
    fn dumps_escapes_del_and_prints_floats_like_python() {
        let text = dumps(&json!({"s": "\u{7f}", "f": 1e-7}));
        assert_eq!(text, "{\n  \"s\": \"\\u007f\",\n  \"f\": 1e-07\n}");
    }

    #[test]
    fn dump_sorts_keys_at_every_depth_and_ends_with_a_newline() {
        let bytes = dump(&json!({"b": 1, "a": {"z": [], "y": {}}}));
        assert_eq!(
            String::from_utf8(bytes).expect("utf8"),
            "{\n  \"a\": {\n    \"y\": {},\n    \"z\": []\n  },\n  \"b\": 1\n}\n"
        );
    }

    #[test]
    fn parse_entry_reports_size_syntax_and_fields() {
        assert_eq!(
            parse_entry(&vec![b' '; MAX_ENTRY + 1]).err().as_deref(),
            Some("over 16 KiB")
        );
        assert_eq!(parse_entry(b"{nope").err().as_deref(), Some("bad JSON"));
        assert_eq!(parse_entry(&[0xff]).err().as_deref(), Some("bad JSON"));
        assert_eq!(
            parse_entry(b"[]").err().as_deref(),
            Some("not a JSON object")
        );
    }

    #[test]
    fn read_entry_refuses_an_oversize_file_on_its_size() {
        let dir = tempfile::tempdir().expect("tempdir");
        let big = dir.path().join("big.json");
        std::fs::write(&big, vec![b' '; MAX_ENTRY + 1]).expect("write");
        let got = read_entry(&big).expect("read");
        assert_eq!(got.err().as_deref(), Some("over 16 KiB"));
        let small = dir.path().join("small.json");
        std::fs::write(&small, b"{nope").expect("write");
        let got = read_entry(&small).expect("read");
        assert_eq!(got.err().as_deref(), Some("bad JSON"));
    }

    #[test]
    fn publish_never_replaces_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(publish(dir.path(), "a.json", b"one").expect("first"));
        assert!(!publish(dir.path(), "a.json", b"two").expect("second"));
        assert_eq!(
            std::fs::read(dir.path().join("a.json")).expect("read"),
            b"one"
        );
        assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1);
    }
}
