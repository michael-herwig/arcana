//! The queue keys of the goal session file, `<git common dir>/hex/goal-session.json`.
//!
//! `goal start` writes them; every queue verb, the classifier and the guard
//! read them here. The goal family's own reader ignores keys it does not know,
//! so a key read here never changes what it does.

use std::fmt;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::console::http::safe::open_regular;

/// The most bytes of the session file read; `guard` refuses a larger file too.
const MAX_BYTES: u64 = 64 * 1024;

/// The queue keys of a goal session; a key the file lacks is `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    /// `Some(true)` when `queue` is 1: the run keeps a decision queue.
    pub queue: Option<bool>,
    /// The door rule set snapshotted at `goal start`.
    pub doors: Option<Value>,
    /// SHA-256 of the snapshotted rule set.
    pub doors_sha: Option<String>,
    /// Rule ids the human's pasted answer pre-authorised.
    pub preauthorised: Option<Vec<String>>,
    /// The `Deadline:` header snapshotted at `goal start`.
    pub deadline: Option<String>,
    /// The `Spend cap:` header snapshotted at `goal start`.
    pub spend_cap: Option<String>,
    /// `running`, `paused` or `done`.
    pub state: Option<String>,
    /// The client session that started the run.
    pub session_id: Option<String>,
    /// The goal file the run follows.
    pub goal_file: Option<String>,
    /// The paths the run may not touch, as stored; read it with [`Session::protected`].
    protected: Option<Value>,
}

impl Session {
    /// True when the session asks for a decision queue.
    #[must_use]
    pub fn queue_on(&self) -> bool {
        self.queue == Some(true)
    }

    /// The protected paths; a trailing `/` marks a directory. Only the classifier
    /// reads them, so a malformed list fails here and not in `read`: `guard` reads
    /// this file too and ignores the key.
    ///
    /// # Errors
    /// A message when `protected` is not a list of strings.
    pub fn protected(&self) -> Result<Vec<String>, String> {
        match &self.protected {
            None => Ok(Vec::new()),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<Vec<String>>>()
                .ok_or_else(|| "protected is not a list of strings".to_owned()),
            Some(_) => Err("protected is not a list of strings".to_owned()),
        }
    }
}

/// Why the session file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionError(pub String);

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SessionError {}

/// Reads the queue keys of the goal session of `common_dir`. A missing file
/// reads as a session with no keys.
///
/// # Errors
/// [`SessionError`] when the file cannot be read, is not a JSON object, or
/// holds a queue key of the wrong type.
pub fn read(common_dir: &Path) -> Result<Session, SessionError> {
    let path = common_dir.join("hex").join("goal-session.json");
    let refuse = |why: String| SessionError(format!("{}: {why}", path.display()));
    // Opened without following a link and checked on the handle, so a symlink swapped in
    // is refused; the mode is not checked because the goal family keeps the file's own mode.
    let file = match open_regular(&path) {
        Ok(file) => file,
        Err(_)
            if std::fs::symlink_metadata(&path)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Ok(Session::default());
        }
        Err(error) => return Err(refuse(error.to_string())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| refuse(error.to_string()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(refuse("larger than 64 KiB".to_owned()));
    }
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|error| SessionError(format!("{}: {error}", path.display())))?;
    from_value(&value).map_err(|why| SessionError(format!("{}: {why}", path.display())))
}

/// Reads the queue keys out of a session object.
fn from_value(value: &Value) -> Result<Session, String> {
    let Some(object) = value.as_object() else {
        return Err("not a JSON object".to_owned());
    };
    let text = |key: &str| -> Result<Option<String>, String> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(format!("{key} is not a string")),
        }
    };
    let strings = |key: &str| -> Result<Option<Vec<String>>, String> {
        let not_list = || format!("{key} is not a list of strings");
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<Vec<String>>>()
                .map(Some)
                .ok_or_else(not_list),
            Some(_) => Err(not_list()),
        }
    };
    // The goal family compares `queue == 1`: the integer, its float and `true` all count.
    let queue = match object.get("queue") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(flag)) => Some(*flag),
        Some(Value::Number(n)) => Some(n.as_f64() == Some(1.0)),
        Some(_) => return Err("queue is not a number".to_owned()),
    };
    Ok(Session {
        queue,
        doors: object.get("doors").filter(|v| !v.is_null()).cloned(),
        doors_sha: text("doors_sha")?,
        preauthorised: strings("preauthorised")?,
        deadline: text("deadline")?,
        spend_cap: text("spend_cap")?,
        state: text("state")?,
        session_id: text("session_id")?,
        goal_file: text("goal_file")?,
        protected: object.get("protected").filter(|v| !v.is_null()).cloned(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Writes `text` as the session file, mode 0600 as `goal start` leaves it.
    fn write_text(dir: &Path, text: &str) {
        let hex = dir.join("hex");
        std::fs::create_dir_all(&hex).expect("mkdir");
        let file = hex.join("goal-session.json");
        std::fs::write(&file, text).expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let private = |mode| std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&hex, private(0o700)).expect("chmod");
            std::fs::set_permissions(&file, private(0o600)).expect("chmod");
        }
    }

    fn write(dir: &Path, value: &Value) {
        write_text(dir, &value.to_string());
    }

    #[test]
    fn a_missing_file_and_a_session_without_queue_keys_read_as_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(read(dir.path()).expect("absent"), Session::default());
        write(
            dir.path(),
            &json!({"v": 1, "session_id": "s", "goal_file": "g.md", "state": "running"}),
        );
        let session = read(dir.path()).expect("legacy");
        assert_eq!(session.queue, None);
        assert_eq!(session.doors, None);
        assert_eq!(session.doors_sha, None);
        assert_eq!(session.preauthorised, None);
        assert_eq!(session.deadline, None);
        assert_eq!(session.spend_cap, None);
        assert_eq!(session.state.as_deref(), Some("running"));
        assert_eq!(session.session_id.as_deref(), Some("s"));
        assert!(!session.queue_on());
    }

    #[test]
    fn every_queue_key_is_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            &json!({
                "v": 1, "state": "paused", "queue": 1,
                "doors": [{"rule": "dep.lock", "globs": ["*.lock"]}],
                "doors_sha": "abc", "preauthorised": ["dep.lock"],
                "deadline": "2026-12-31T00:00:00Z", "spend_cap": "80% five-hour"
            }),
        );
        let session = read(dir.path()).expect("read");
        assert!(session.queue_on());
        assert_eq!(session.state.as_deref(), Some("paused"));
        assert_eq!(session.doors_sha.as_deref(), Some("abc"));
        assert_eq!(session.preauthorised, Some(vec!["dep.lock".to_owned()]));
        assert_eq!(session.deadline.as_deref(), Some("2026-12-31T00:00:00Z"));
        assert_eq!(session.spend_cap.as_deref(), Some("80% five-hour"));
        assert!(session.doors.is_some());
    }

    #[test]
    fn queue_counts_as_set_only_for_one() {
        for (value, on) in [
            (json!(1), true),
            (json!(1.0), true),
            (json!(true), true),
            (json!(0), false),
            (json!(2), false),
            (json!(false), false),
        ] {
            let dir = tempfile::tempdir().expect("tempdir");
            write(dir.path(), &json!({"queue": value}));
            assert_eq!(read(dir.path()).expect("read").queue_on(), on, "{value}");
        }
    }

    #[test]
    fn a_key_of_the_wrong_type_or_a_broken_file_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        for bad in [
            json!({"doors_sha": 4}),
            json!({"preauthorised": "dep.lock"}),
            json!({"preauthorised": [1]}),
            json!({"queue": "yes"}),
            json!(["not", "an", "object"]),
        ] {
            write(dir.path(), &bad);
            assert!(read(dir.path()).is_err(), "{bad}");
        }
        write_text(dir.path(), "{");
        assert!(read(dir.path()).is_err());
    }

    #[test]
    fn protected_is_read_as_a_list_of_strings() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(dir.path(), &json!({"protected": ["docs/", "x.txt"]}));
        assert_eq!(
            read(dir.path()).expect("read").protected(),
            Ok(vec!["docs/".to_owned(), "x.txt".to_owned()])
        );
        for bad in [json!("docs/"), json!([1])] {
            write(dir.path(), &json!({"protected": bad}));
            assert!(read(dir.path()).expect("read").protected().is_err());
        }
    }

    #[test]
    fn a_session_file_over_the_limit_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(dir.path(), &json!({"pad": "x".repeat(70 * 1024)}));
        assert!(read(dir.path()).is_err(), "over 64 KiB");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_session_file_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(dir.path(), &json!({"queue": 1}));
        let file = dir.path().join("hex/goal-session.json");
        let real = dir.path().join("hex/real.json");
        std::fs::rename(&file, &real).expect("rename");
        std::os::unix::fs::symlink(&real, &file).expect("symlink");
        assert!(read(dir.path()).is_err(), "symlink");
    }
}
