//! Rule E (the discussion lock), rule F (the goal loop) and the bounds that keep
//! a hostile repository from making a decision slow or unbounded.

use std::fs::Metadata;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::bounded::Session;
use super::repo::Hit;
use super::{Context, Decision, Failure, Kind};
use crate::invocation;
use crate::py::{repr, resolve};
use crate::queue::session::slots;
use crate::state::discussions::discussions;
use crate::state::homes::homes;
use crate::state::worktrees::worktrees;

/// `hex.md` larger than this resolves its homes from the shipped defaults.
const MEMORY_BYTES: u64 = 256 * 1024;
/// A `hex.md` line longer than this makes the Pointers scan quadratic.
const MEMORY_LINE: usize = 1000;
/// Directory entries one discussions home may hold.
const HOME_ENTRIES: usize = 2000;
/// `*.md` files one discussions home may hold.
const HOME_FILES: usize = 256;
/// Bytes of one discussion file.
const DISCUSSION_BYTES: u64 = 1024 * 1024;
/// Bytes of the goal-session file.
const GOAL_BYTES: u64 = 64 * 1024;

/// A goal-session file of this session, validated.
struct Goal {
    file: String,
    state: String,
    protected: Vec<String>,
    /// The recorded worktree of an orphaned slot.
    gone: Option<String>,
}

impl Goal {
    fn live(&self) -> bool {
        self.state != "done"
    }
}

/// The way out of a loop whose slot is orphaned.
fn way_out(gone: &str) -> String {
    format!(
        "Its worktree `{gone}` is not there. If you deleted it, run `git worktree prune` \
         (`git worktree unlock` it first when it is locked); if you moved it, run `git worktree repair <its new path>`."
    )
}

fn io_failure(path: &Path, error: &std::io::Error) -> Failure {
    if error.kind() == std::io::ErrorKind::NotFound {
        let shown = repr(&path.to_string_lossy());
        Failure::new(format!("[Errno 2] No such file or directory: {shown}"))
    } else {
        Failure::new(error.to_string())
    }
}

/// `path` is `base` or inside it.
fn under(path: &str, base: &str) -> bool {
    path == base || path.starts_with(&format!("{}/", base.trim_end_matches('/')))
}

/// The path with `/` separators, the form git prints and the goal's protected entries use:
/// with `\` on Windows no edit target matches a protected file.
fn text(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Is `hex.md` small enough, with short enough lines, for the Pointers scan?
fn sane_memory(memory: &Path) -> Result<bool, Failure> {
    let size = std::fs::metadata(memory)
        .map_err(|e| io_failure(memory, &e))?
        .len();
    if size > MEMORY_BYTES {
        return Ok(false);
    }
    let bytes = std::fs::read(memory).map_err(|e| io_failure(memory, &e))?;
    Ok(bytes
        .split(|b| *b == b'\n')
        .all(|line| line.len() <= MEMORY_LINE))
}

/// A discussion file must be regular and at most 1 MiB; `stat` follows links.
fn bad_discussion(path: &Path) -> Result<bool, Failure> {
    let meta: Metadata = std::fs::metadata(path).map_err(|e| io_failure(path, &e))?;
    Ok(!meta.is_file() || meta.len() > DISCUSSION_BYTES)
}

/// Fails when the discussions home holds more than the bounds allow.
fn check_home(home: &Path) -> Result<(), Failure> {
    let (mut entries, mut files) = (0_usize, 0_usize);
    for entry in std::fs::read_dir(home).map_err(|e| io_failure(home, &e))? {
        let entry = entry.map_err(|e| io_failure(home, &e))?;
        entries += 1;
        if entries > HOME_ENTRIES {
            return Err(Failure::new("discussions home has over 2000 entries"));
        }
        if entry.file_name().to_string_lossy().ends_with(".md") {
            files += 1;
            if files > HOME_FILES || bad_discussion(&entry.path())? {
                return Err(Failure::new(
                    "discussions home holds over 256 files, a non-regular file or one over 1 MiB",
                ));
            }
        }
    }
    Ok(())
}

/// Rule E: while a discussion is active and uncommitted, no project file but the
/// discussion machinery itself may be edited.
pub(super) fn discussion_lock(
    ctx: &Context<'_>,
    session: &Session,
    target: &Path,
) -> Result<Vec<Hit>, Failure> {
    let target = text(target);
    if !under(&target, &text(&resolve(&ctx.root))) {
        return Ok(Vec::new());
    }
    let memory = sane_memory(&ctx.memory)?.then_some(ctx.memory.as_path());
    let hs = homes(memory);
    let home = ctx.root.join(&hs.discussions.path);
    if home.is_dir() {
        check_home(&home)?;
    }
    let found = discussions(&ctx.root, &hs);
    session.check()?;
    let locks: Vec<String> = found
        .into_iter()
        .filter(|d| d.locks)
        .map(|d| d.path)
        .collect();
    if locks.is_empty() {
        return Ok(Vec::new());
    }
    let inside = |path: PathBuf| under(&target, &text(&resolve(&path)));
    let free = inside(ctx.root.join(&hs.discussions.path))
        || inside(ctx.root.join(&hs.research.path))
        || target == text(&resolve(&ctx.memory))
        || inside(ctx.root.join(&hs.retro.path).join("inbox"));
    if free {
        return Ok(Vec::new());
    }
    let named: Vec<String> = locks.iter().map(|p| format!("`{p}`")).collect();
    Ok(vec![(
        Kind::Deny,
        format!(
            "hex-guard: discussion {} is State: active and uncommitted, so project edits are locked. \
             Finish, hand off or park it (State: parked) first.",
            named.join(", ")
        ),
    )])
}

/// The Python type name of a JSON value, for the `AttributeError` text of `.get`.
fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// Python truthiness of a JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `(envelope.get("raw") or {}).get(key)`: a truthy non-object `raw` is an `AttributeError`.
fn raw_field<'a>(ctx: &Context<'a>, key: &str) -> Result<Option<&'a Value>, Failure> {
    match ctx.envelope.get("raw") {
        Some(Value::Object(raw)) => Ok(raw.get(key)),
        Some(other) if truthy(other) => Err(Failure::new(format!(
            "'{}' object has no attribute 'get'",
            type_name(other)
        ))),
        _ => Ok(None),
    }
}

/// Python `==` between two JSON values, where `null` is `None` and numbers and booleans compare by value.
fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    let number = |value: &Value| match value {
        Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        Value::Number(n) => n.as_f64(),
        _ => None,
    };
    match (a.filter(|v| !v.is_null()), b.filter(|v| !v.is_null())) {
        (None, None) => true,
        (Some(left), Some(right)) => match (number(left), number(right)) {
            (Some(l), Some(r)) => (l - r).abs() < f64::EPSILON,
            _ => left == right,
        },
        _ => false,
    }
}

/// Python's `json.JSONDecodeError` text for the two faults serde words differently:
/// a value missing at the end of the text, and an object key that is not a string.
/// Any other fault keeps serde's wording.
fn json_message(text: &str, error: &serde_json::Error) -> String {
    let said = error.to_string();
    let (what, char_at) = if said.starts_with("EOF while parsing a value") {
        ("Expecting value", text.chars().count())
    } else if said.starts_with("key must be a string") {
        let line_start: usize = text
            .split_inclusive('\n')
            .take(error.line().saturating_sub(1))
            .map(str::len)
            .sum();
        let at = (line_start + error.column().saturating_sub(1)).min(text.len());
        let boundary = (0..=at)
            .rev()
            .find(|i| text.is_char_boundary(*i))
            .unwrap_or(0);
        (
            "Expecting property name enclosed in double quotes",
            text.get(..boundary).unwrap_or_default().chars().count(),
        )
    } else {
        return said;
    };
    let head: String = text.chars().take(char_at).collect();
    let line = head.matches('\n').count() + 1;
    let column = head.rfind('\n').map_or(char_at + 1, |nl| {
        char_at - head.get(..nl).unwrap_or_default().chars().count()
    });
    format!("{what}: line {line} column {column} (char {char_at})")
}

/// The goal sessions of this client session across every worktree (`adr_0036`
/// C-3604): the live ones, else the done ones. A file that cannot be read fails
/// the call unless a live one matches, because it may be this client's live loop.
fn goals(ctx: &Context<'_>, session: &Session) -> Result<Vec<Goal>, Failure> {
    let common = session.git(
        Path::new(ctx.cwd),
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let dir = crate::py::py_strip(&common.stdout);
    if !common.success() || dir.is_empty() {
        return Ok(Vec::new());
    }
    let main = Path::new(dir).join("hex").join("goal-session.json");
    let mut unreadable = None;
    // Read again without a live match: a `--rebind` during the first pass may have moved the loop past it.
    for _ in 0..2 {
        let mut found = Vec::new();
        for slot in slots(Path::new(dir)) {
            let gone = slot.orphaned.then(|| text(&slot.worktree));
            match goal(ctx, &slot.path) {
                Ok(goal) => found.extend(goal.map(|goal| Goal { gone, ..goal })),
                // A golden pins the text for the main checkout's file, so only a linked one is named.
                Err(failure) if slot.path == main => unreadable = Some(failure),
                Err(failure) => {
                    // The reason is cut at 200 characters, so the commands and the file lead.
                    let way = gone.map_or("", |_| {
                        "`git worktree prune` if deleted (unlock a locked one first), `git worktree repair <new path>` if moved: "
                    });
                    unreadable = Some(Failure::new(format!(
                        "{way}`{}`: {failure}",
                        text(&slot.path)
                    )));
                }
            }
            session.check()?;
        }
        let live = found.iter().any(Goal::live);
        if live || (unreadable.is_none() && !found.is_empty()) {
            found.retain(|goal| goal.live() == live);
            return Ok(found);
        }
    }
    unreadable.map_or(Ok(Vec::new()), Err)
}

/// The validated goal-session at `path`, `None` when it is absent or another session's.
fn goal(ctx: &Context<'_>, path: &Path) -> Result<Option<Goal>, Failure> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(io_failure(path, &e)),
    };
    if !meta.is_file() || meta.len() > GOAL_BYTES {
        return Err(Failure::new(
            "goal-session.json is not a regular file of at most 64 KiB",
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| io_failure(path, &e))?;
    let json = std::str::from_utf8(&bytes).map_err(|e| Failure::new(e.to_string()))?;
    let parsed: Value =
        serde_json::from_str(json).map_err(|e| Failure::new(json_message(json, &e)))?;
    let Value::Object(g) = parsed else {
        return Err(Failure::new("goal-session.json is not a JSON object"));
    };
    let envelope_id = match ctx.envelope.get("session_id") {
        Some(id) if !id.is_null() => Some(id),
        _ => raw_field(ctx, "session_id")?,
    };
    let one = Value::from(1);
    if !same(g.get("v"), Some(&one)) || !same(g.get("session_id"), envelope_id) {
        return Ok(None);
    }
    let strings = |v: Option<&Value>| -> Option<Vec<String>> {
        v?.as_array()?
            .iter()
            .map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let field = |key: &str| g.get(key).and_then(Value::as_str).map(str::to_owned);
    match (
        field("session_id"),
        field("goal_file"),
        field("state"),
        strings(g.get("protected")),
    ) {
        (Some(_), Some(goal_file), Some(state), Some(protected))
            if matches!(state.as_str(), "running" | "paused" | "done") =>
        {
            Ok(Some(Goal {
                file: goal_file,
                state,
                protected,
                gone: None,
            }))
        }
        _ => Err(Failure::new("goal-session.json has a wrong field type")),
    }
}

/// Rule F for an edit: the goal loop may not edit the files that gate it.
pub(super) fn goal_edit(
    ctx: &Context<'_>,
    session: &Session,
    target: &Path,
) -> Result<Vec<Hit>, Failure> {
    let goals = goals(ctx, session)?;
    if goals.is_empty() {
        return Ok(Vec::new());
    }
    let found = worktrees(Path::new(ctx.cwd));
    session.check()?;
    // `worktree list` still names the old path of a worktree moved with plain `mv`,
    // so the one git runs in is asked too.
    let here = session.git(Path::new(ctx.cwd), &["rev-parse", "--show-toplevel"])?;
    let here = here
        .success()
        .then(|| crate::py::py_strip(&here.stdout).to_owned());
    let inside = text(target);
    let Some(top) = found
        .iter()
        .map(|w| w.path.as_str())
        .chain(here.as_deref())
        .map(|path| text(&resolve(Path::new(path))))
        .filter(|w| under(&inside, w))
        .reduce(|best, w| if w.len() > best.len() { w } else { best })
    else {
        return Ok(Vec::new());
    };
    // Strip in the `/` text form: `top` as a Windows `Path` would parse `//?/C:` as a UNC share and never match.
    let rel = inside.strip_prefix(top.as_str()).map_or_else(
        || inside.clone(),
        |rest| rest.trim_start_matches('/').to_owned(),
    );
    let rel = if rel.is_empty() { ".".to_owned() } else { rel };
    let protects = |goal: &&Goal| {
        goal.protected.iter().any(|entry| {
            let e = entry.strip_prefix("./").unwrap_or(entry);
            rel == e || (e.ends_with('/') && rel.starts_with(e))
        })
    };
    Ok(goals.iter().find(protects).map_or_else(Vec::new, |goal| {
        let mut reason = format!(
            "hex-guard: `{rel}` is protected by the goal loop `{}`; the loop may not edit its own gate files.",
            goal.file
        );
        if let Some(gone) = &goal.gone {
            reason = format!("{reason} {}", way_out(gone));
        }
        vec![(Kind::Deny, reason)]
    }))
}

/// Rule F at Stop: a running goal loop keeps the turn going.
pub(super) fn stop(ctx: &Context<'_>, session: &Session) -> Result<Option<Decision>, Failure> {
    let goals = goals(ctx, session)?;
    let Some(goal) = goals.iter().find(|goal| goal.state == "running") else {
        return Ok(None);
    };
    if raw_field(ctx, "stop_hook_active")? != Some(&Value::Bool(true)) {
        let running = format!("hex-guard: the goal loop `{}` is still running.", goal.file);
        // `goal pause` finds no live session in an orphaned slot, so it is not offered.
        let way = goal.gone.as_ref().map_or_else(
            || {
                format!(
                    "Continue it, or pause it with `{} goal pause`.",
                    invocation::prefix()
                )
            },
            |gone| way_out(gone),
        );
        return Ok(Some(Decision::deny(format!("{running} {way}"))));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::bounded::Budget;
    use super::*;

    #[test]
    fn json_faults_read_like_python_where_serde_words_them_differently() {
        let said =
            |text: &str| json_message(text, &serde_json::from_str::<Value>(text).expect_err("bad"));
        assert_eq!(said(""), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(said("  \n "), "Expecting value: line 2 column 2 (char 4)");
        assert_eq!(
            said("{not json"),
            "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"
        );
        assert_eq!(
            said("{\n  1: 2}"),
            "Expecting property name enclosed in double quotes: line 2 column 3 (char 4)"
        );
        assert!(said("[1 2]").contains("expected"));
    }

    #[test]
    fn under_is_the_path_or_a_child_of_it() {
        assert!(under("/a/b", "/a/b"));
        assert!(under("/a/b/c", "/a/b"));
        assert!(under("/a/b/c", "/a/b/"));
        assert!(under("/x", "/"));
        assert!(!under("/a/bc", "/a/b"));
    }

    #[test]
    fn python_equality_treats_null_as_none_and_numbers_by_value() {
        let (one, yes, float, s) = (json!(1), json!(true), json!(1.0), json!("1"));
        assert!(same(Some(&one), Some(&yes)));
        assert!(same(Some(&one), Some(&float)));
        assert!(same(None, Some(&Value::Null)));
        assert!(!same(Some(&one), Some(&s)));
        assert!(!same(Some(&one), None));
        assert!(same(Some(&s), Some(&json!("1"))));
    }

    #[test]
    fn a_truthy_raw_that_is_not_an_object_has_no_get() {
        for (value, want) in [
            (json!([1]), Some("'list' object has no attribute 'get'")),
            (json!("x"), Some("'str' object has no attribute 'get'")),
            (json!(2.5), Some("'float' object has no attribute 'get'")),
            (json!(7), Some("'int' object has no attribute 'get'")),
            (json!(true), Some("'bool' object has no attribute 'get'")),
            (json!([]), None),
            (json!(0), None),
            (json!(null), None),
        ] {
            let envelope = json!({"raw": value});
            let map = envelope.as_object().expect("object");
            let ctx = Context {
                envelope: map,
                cwd: "/",
                memory: PathBuf::new(),
                root: PathBuf::new(),
                budget: Budget::new(std::time::Duration::from_secs(1)),
            };
            let got = raw_field(&ctx, "k").err().map(|f| f.to_string());
            assert_eq!(got.as_deref(), want, "{value}");
        }
    }
}
