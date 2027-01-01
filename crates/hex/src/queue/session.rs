//! The goal session files, one per worktree at `<git dir>/hex/goal-session.json`,
//! the resolver that finds one (`adr_0036`) and the queue keys read out of it.
//!
//! `goal start` writes them; every queue verb, the classifier and the guard
//! read them here. The goal family's own reader ignores keys it does not know,
//! so a key read here never changes what it does.

use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::console::http::safe::open_regular;
use crate::git;
use crate::py::py_strip;
use crate::rundir;

/// The variable the client names its own session in.
const SESSION_ENV: &str = "CLAUDE_CODE_SESSION_ID";

/// The most worktrees [`current`] visits along `hex-plan` notes.
const PLAN_HOPS: usize = 4;

/// The most bytes read of the session file or of a git-directory note; `guard` refuses
/// a larger session file too.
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

    /// True for a `running` or `paused` session.
    #[must_use]
    pub fn live(&self) -> bool {
        matches!(self.state.as_deref(), Some("running" | "paused"))
    }

    /// The length of this goal's slug when `branch` is its track branch `hex/<slug>--*`;
    /// the slug is the goal file's stem, and the length ranks two that both fit.
    fn slug_on(&self, branch: &str) -> Option<usize> {
        let slug = Path::new(self.goal_file.as_deref()?)
            .file_stem()?
            .to_str()?;
        branch
            .strip_prefix("refs/heads/hex/")?
            .strip_prefix(slug)?
            .starts_with("--")
            .then_some(slug.len())
    }

    /// The protected paths; a trailing `/` marks a directory. Only the classifier
    /// reads them, so a malformed list fails here and not on reading: `guard` reads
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

/// The client session id of this process, `None` outside a client session.
#[must_use]
pub fn client_id() -> Option<String> {
    std::env::var(SESSION_ENV).ok().filter(|id| !id.is_empty())
}

/// One session file of the repository.
#[derive(Debug, Clone)]
pub struct Slot {
    /// The session file.
    pub path: PathBuf,
    /// The worktree whose git directory holds it.
    pub worktree: PathBuf,
    /// What the file says.
    pub session: Result<Session, SessionError>,
    /// True when the worktree's directory is not where git recorded it: deleted, or
    /// moved without `git worktree move`. Only rule F and the caller's own
    /// worktree still read such a loop as running.
    pub orphaned: bool,
}

/// The session file below a git directory.
fn session_file(git_dir: &Path) -> PathBuf {
    git_dir.join("hex").join("goal-session.json")
}

/// The slot of `git_dir`, `None` when it has no session file. `place` gives the
/// worktree and [`Slot::orphaned`].
fn slot(git_dir: &Path, place: impl FnOnce() -> (PathBuf, bool)) -> Option<Slot> {
    let path = session_file(git_dir);
    let session = read_file(&path).transpose()?;
    let (worktree, orphaned) = place();
    Some(Slot {
        path,
        worktree,
        session,
        orphaned,
    })
}

/// The text of the git-directory note at `path`, `None` unless it is a regular file of
/// at most [`MAX_BYTES`]. A FIFO opened for a plain read would hang the guard.
fn read_note(path: &Path) -> Option<String> {
    let mut text = String::new();
    let file = open_regular(path).ok()?;
    let read = file.take(MAX_BYTES + 1).read_to_string(&mut text).ok()?;
    (read as u64 <= MAX_BYTES).then_some(text)
}

/// The worktree of the linked git directory `git_dir`, and whether it is orphaned.
fn linked_worktree(git_dir: &Path) -> (PathBuf, bool) {
    let note = git_dir.join("gitdir");
    let Some(text) = read_note(&note) else {
        // Unreadable is not gone: only an absent note orphans the slot.
        let absent = std::fs::symlink_metadata(&note)
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        return (git_dir.to_owned(), absent);
    };
    let named = git::native_path(text.trim_end_matches(['\r', '\n']));
    let mut target = git_dir.join(&named);
    let gone = matches!(target.try_exists(), Ok(false));
    if named.is_relative() {
        target = dunce::canonicalize(&target).unwrap_or(target);
    }
    let worktree = target.parent().unwrap_or(git_dir).to_path_buf();
    (worktree, gone)
}

/// Every session file of the repository: the main checkout's first, then the linked
/// worktrees' by name. A worktree that is gone is flagged [`Slot::orphaned`].
#[must_use]
pub fn slots(common_dir: &Path) -> Vec<Slot> {
    // As git does: the main worktree is the common directory without its `.git`.
    let main = common_dir
        .parent()
        .filter(|_| common_dir.ends_with(".git"))
        .unwrap_or(common_dir);
    let mut found: Vec<Slot> = slot(common_dir, || (main.to_path_buf(), false))
        .into_iter()
        .collect();
    let linked = common_dir.join("worktrees");
    let listed = std::fs::read_dir(&linked)
        .and_then(|entries| entries.map(|e| e.map(|e| e.path())).collect());
    let mut dirs: Vec<PathBuf> = match listed {
        Ok(dirs) => dirs,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            // A list that cannot be read may hide a loop, so it counts as unreadable.
            let why = format!("{}: {error}", linked.display());
            found.push(Slot {
                path: linked.clone(),
                worktree: linked,
                session: Err(SessionError(why)),
                orphaned: false,
            });
            Vec::new()
        }
    };
    dirs.sort();
    found.extend(
        dirs.iter()
            .filter_map(|dir| slot(dir, || linked_worktree(dir))),
    );
    found
}

/// The one item of `items`, `None` for none or several.
fn only<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    items.next().filter(|_| items.next().is_none())
}

/// The live session the worktree of `root` belongs to, for the client session `client`:
/// the one with that id, else the one its place names (its own, the goal of its track
/// branch, or either of those for the worktree that holds its plan). An orphaned slot
/// counts only when it is the own one of `root`.
///
/// # Errors
/// [`SessionError`] outside a repository, for an unreadable session file of a visited
/// worktree, or for any unreadable one when the answer would be none.
pub fn current(root: &Path, client: Option<&str>) -> Result<Option<Session>, SessionError> {
    let common = rundir::common_dir(root).map_err(|error| SessionError(error.to_string()))?;
    let mut all = slots(&common);
    if all.iter().any(|slot| slot.orphaned) {
        // git still works in a worktree moved with plain `mv`, so its loop keeps its own slot.
        let out = git::run(root, &["rev-parse", "--path-format=absolute", "--git-dir"]);
        let own = session_file(&git::native_path(py_strip(&out.stdout)));
        all.retain(|slot| !slot.orphaned || slot.path == own);
    }
    let live = || {
        all.iter()
            .filter_map(|slot| slot.session.as_ref().ok())
            .filter(|session| session.live())
    };
    // Nothing live and nothing unreadable: the answer is none wherever `root` is, without a git call.
    if live().next().is_none() && all.iter().all(|slot| slot.session.is_ok()) {
        return Ok(None);
    }
    if let Some(id) = client.filter(|id| !id.is_empty())
        && let Some(found) = only(live().filter(|s| s.session_id.as_deref() == Some(id)))
    {
        return Ok(Some(found.clone()));
    }
    let mut dir = root.to_path_buf();
    for _ in 0..PLAN_HOPS {
        let out = git::run(
            &dir,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
                "--git-dir",
            ],
        );
        let mut paths = py_strip(&out.stdout).lines().map(git::native_path);
        // A plan outside this repository leads nowhere.
        let (true, Some(of), Some(git_dir)) = (out.success(), paths.next(), paths.next()) else {
            break;
        };
        if of != git::native_path(&common.to_string_lossy()) {
            break;
        }
        if let Some(own) = read_file(&session_file(&git_dir))?.filter(Session::live) {
            return Ok(Some(own));
        }
        let head = git::run(&dir, &["symbolic-ref", "--quiet", "HEAD"]);
        if head.success() {
            let branch = py_strip(&head.stdout);
            if let Some(longest) = live().filter_map(|s| s.slug_on(branch)).max()
                && let Some(found) = only(live().filter(|s| s.slug_on(branch) == Some(longest)))
            {
                return Ok(Some(found.clone()));
            }
        }
        let Some(next) = read_note(&git_dir.join("hex-plan"))
            .and_then(|plan| Path::new(&plan).parent().map(Path::to_path_buf))
        else {
            break;
        };
        dir = next;
    }
    match all.into_iter().find_map(|slot| slot.session.err()) {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

/// The session that started `goal` (the repo-relative goal file): the one live one,
/// else the one done one. Two at one stage prove nothing, so they give `None`.
#[must_use]
pub fn of_goal(common_dir: &Path, goal: &str) -> Option<Session> {
    let (live, done): (Vec<Session>, Vec<Session>) = slots(common_dir)
        .into_iter()
        .filter(|slot| !slot.orphaned)
        .filter_map(|slot| slot.session.ok())
        .filter(|s| s.goal_file.as_deref() == Some(goal))
        .filter(|s| s.live() || s.state.as_deref() == Some("done"))
        .partition(Session::live);
    only(if live.is_empty() { done } else { live }.into_iter())
}

/// The goal files of the live sessions other than `current`'s: a gate leaves their
/// records out. Without a current session it leaves out nothing.
#[must_use]
pub fn other_goals(common_dir: &Path, current: Option<&Session>) -> BTreeSet<String> {
    let Some(current) = current else {
        return BTreeSet::new();
    };
    slots(common_dir)
        .into_iter()
        .filter(|slot| !slot.orphaned)
        .filter_map(|slot| slot.session.ok())
        .filter(|s| s.live() && s.goal_file != current.goal_file)
        .filter_map(|s| s.goal_file)
        .collect()
}

/// The session a commit of the worktree `wt`, asked for from `root`, belongs to:
/// the one `wt` is tied to, else [`current`] of `root`.
///
/// # Errors
/// As [`current`].
pub(crate) fn of_commit(wt: &Path, root: &Path) -> Result<Option<Session>, SessionError> {
    let client = client_id();
    match current(wt, client.as_deref())? {
        Some(session) => Ok(Some(session)),
        None => current(root, client.as_deref()),
    }
}

/// The goal files a gate run from `root` leaves out (`adr_0036` C-3606): [`other_goals`] of
/// this process's [`current`] session.
///
/// # Errors
/// As [`current`].
pub fn hidden_goals(root: &Path, common_dir: &Path) -> Result<BTreeSet<String>, SessionError> {
    Ok(other_goals(
        common_dir,
        current(root, client_id().as_deref())?.as_ref(),
    ))
}

/// Reads one session file, `None` when it is absent.
///
/// # Errors
/// [`SessionError`] when the file cannot be read, is not a JSON object, or
/// holds a queue key of the wrong type.
fn read_file(path: &Path) -> Result<Option<Session>, SessionError> {
    let refuse = |why: String| SessionError(format!("{}: {why}", path.display()));
    // Opened without following a link and checked on the handle, so a symlink swapped in
    // is refused; the mode is not checked because the goal family keeps the file's own mode.
    let file = match open_regular(path) {
        Ok(file) => file,
        Err(_)
            if std::fs::symlink_metadata(path)
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound) =>
        {
            return Ok(None);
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
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| refuse(error.to_string()))?;
    from_value(&value).map(Some).map_err(refuse)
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

    /// The session file of `dir` alone; an absent one has no keys.
    fn read(dir: &Path) -> Result<Session, SessionError> {
        read_file(&session_file(dir)).map(Option::unwrap_or_default)
    }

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
