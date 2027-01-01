//! The plan writers: `transition`, `commit`, `review_write` and the byte-exact
//! read and atomic write they share (`hexlib/plan.py`).

use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::parse::{read, resolve};
use crate::git;
use crate::py::{self, py_strip, re, rel, repr};
use crate::refs;
use crate::report::PLAN_STATES;
use crate::state::memory::find_memory;
use crate::state::plans::{pipeline_table, plan_status};

/// The file beside `hex.md` that holds the lessons of finished work.
const ARCHIVE: &str = "hex-archive.md";
/// The commit message `plan commit` uses.
const COMMIT_MESSAGE: &str = "docs(plan): record the plan status and the hex memory";
/// The `- State: <word>` line: prefix, the State word, the rest.
static STATE_LINE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)^(-\s+State:\s*)([^\s<]+)(.*)$"));
/// First private-use code point standing for raw byte 0x80 in [`read_exact`].
const ESCAPE_BASE: u32 = 0xF700;

/// The text of a plan file with every byte kept: an invalid UTF-8 byte `b`
/// reads as the private-use char `U+F700 + b` and [`write_atomic`] turns it
/// back (`plan._read(exact=True)`, Python's `surrogateescape`). Line endings
/// are kept; an unreadable file reads as empty.
// shortcut: a plan that holds a genuine U+F780..U+F7FF char writes it back as a raw byte; switch to a byte-based line model when a plan needs those.
#[must_use]
pub(crate) fn read_exact(path: &Path) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(
            chunk
                .invalid()
                .iter()
                .filter_map(|&b| char::from_u32(ESCAPE_BASE + u32::from(b))),
        );
    }
    text
}

/// The bytes [`read_exact`] decoded `text` from.
fn encode_exact(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match u32::from(c).checked_sub(ESCAPE_BASE).map(u8::try_from) {
            Some(Ok(b)) if b >= 0x80 => out.push(b),
            _ => {
                let mut buf = [0_u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out
}

/// Python's `str.splitlines(keepends=True)`.
fn split_keepends(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !matches!(
            c,
            '\n' | '\r'
                | '\u{b}'
                | '\u{c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            continue;
        }
        let mut end = at + c.len_utf8();
        if c == '\r' && chars.next_if(|&(_, next)| next == '\n').is_some() {
            end += 1;
        }
        lines.push(text.get(start..end).unwrap_or_default());
        start = end;
    }
    if start < text.len() {
        lines.push(text.get(start..).unwrap_or_default());
    }
    lines
}

/// Writes `text` through the plan's own `.<name>.tmp` sibling, keeps the mode,
/// then renames onto the real path, so a symlinked plan keeps its link and a
/// failed write leaves the plan as it was (`plan.write_atomic`).
///
/// # Errors
/// `write failed: <cause>`; the temp file is removed and nothing changed.
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let target = py::resolve(path);
    let name = target
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let tmp = target.with_file_name(format!(".{name}.tmp"));
    let written = (|| -> std::io::Result<()> {
        let mut out = std::fs::File::create(&tmp)?;
        out.write_all(&encode_exact(text))?;
        out.sync_all()?;
        std::fs::set_permissions(&tmp, std::fs::metadata(&target)?.permissions())?;
        std::fs::rename(&tmp, &target)
    })();
    written.map_err(|error| {
        // The temp file may be missing; nothing else to clean.
        let _ = std::fs::remove_file(&tmp);
        format!("write failed: {error}")
    })
}

/// The legal next States from `from`, in lifecycle order; a federated plan
/// lands through `landing`, a single-repo plan goes straight to `done`.
fn legal(from: &str, federated: bool) -> Vec<String> {
    let next: &[&str] = match from {
        "planning" => &["plan-approved"],
        "plan-approved" => &["executing"],
        "executing" => &["review"],
        "review" if federated => &["executing", "landing"],
        "review" => &["executing", "done"],
        "landing" => &["done"],
        _ => &[],
    };
    PLAN_STATES
        .iter()
        .filter(|s| next.contains(s))
        .map(|s| (*s).to_owned())
        .collect()
}

/// The answer of [`transition`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Transition {
    pub(crate) ok: bool,
    pub(crate) plan: String,
    pub(crate) from: Option<String>,
    pub(crate) to: String,
    pub(crate) changed: bool,
    pub(crate) legal: Vec<String>,
    pub(crate) error: Option<String>,
}

impl Transition {
    /// The envelope, `error` last when set.
    #[must_use]
    pub(crate) fn to_map(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("ok".to_owned(), Value::Bool(self.ok));
        map.insert("command".to_owned(), Value::from("plan transition"));
        map.insert("plan".to_owned(), Value::from(self.plan.as_str()));
        map.insert("from".to_owned(), Value::from(self.from.clone()));
        map.insert("to".to_owned(), Value::from(self.to.as_str()));
        map.insert("changed".to_owned(), Value::Bool(self.changed));
        map.insert("legal".to_owned(), Value::from(self.legal.clone()));
        if let Some(error) = &self.error {
            map.insert("error".to_owned(), Value::from(error.as_str()));
        }
        map
    }
}

/// Moves the plan's `- State:` to `to` along a legal edge (`plan.transition`).
#[must_use]
pub(crate) fn transition(root: &Path, path: &Path, to: &str) -> Transition {
    let file = resolve(root, path);
    let mut res = Transition {
        ok: false,
        plan: rel(root, &file),
        from: None,
        to: to.to_owned(),
        changed: false,
        legal: Vec::new(),
        error: None,
    };
    if !file.is_file() {
        res.error = Some("plan file not found".to_owned());
        return res;
    }
    let text = read_exact(&file);
    let status = plan_status(&text);
    res.from.clone_from(&status.state);
    let (Some(state_line), Some(from)) = (status.line, status.state.clone()) else {
        res.error = Some("no `- State:` line in the first 40 lines; nothing written".to_owned());
        return res;
    };
    let federated = pipeline_table(&text).is_some_and(|t| t.columns.iter().any(|c| c == "Repo"));
    res.legal = legal(&from, federated);
    let known = PLAN_STATES.join(", ");
    if !PLAN_STATES.contains(&to) {
        res.error = Some(format!("unknown state {}; states: {known}", repr(to)));
    } else if !PLAN_STATES.contains(&from.as_str()) {
        res.error = Some(format!(
            "current State {} is not one of {known}; fix it by hand",
            repr(&from)
        ));
    } else if to == from {
        res.ok = true;
    } else if !res.legal.iter().any(|s| s == to) {
        let options = if res.legal.is_empty() {
            "none (terminal)".to_owned()
        } else {
            res.legal.join(", ")
        };
        res.error = Some(format!(
            "illegal move {from} -> {to}; legal from {from}: {options}"
        ));
    } else {
        rewrite_state(&mut res, &file, &text, state_line, &from, federated);
    }
    res
}

/// Replaces the State word on `state_line` and writes the plan.
fn rewrite_state(
    res: &mut Transition,
    file: &Path,
    text: &str,
    state_line: usize,
    from: &str,
    federated: bool,
) {
    let mut lines: Vec<String> = split_keepends(text)
        .into_iter()
        .map(str::to_owned)
        .collect();
    let replaced = lines
        .get(state_line - 1)
        .and_then(|line| STATE_LINE_RE.captures(line))
        .filter(|caps| caps.get(2).is_some_and(|m| m.as_str() == from))
        .map(|caps| {
            let part = |i: usize| caps.get(i).map_or("", |m| m.as_str());
            format!("{}{}{}", part(1), res.to, part(3))
        });
    let Some(line) = replaced else {
        res.error = Some(format!(
            "State line {state_line} has an unexpected shape; nothing written"
        ));
        return;
    };
    if let Some(slot) = lines.get_mut(state_line - 1) {
        *slot = line;
    }
    if let Err(error) = write_atomic(file, &lines.concat()) {
        res.error = Some(error);
        return;
    }
    res.ok = true;
    res.changed = true;
    res.legal = legal(&res.to, federated);
}

/// `path` relative to `top`, both as real paths, in POSIX form; `None` when outside.
fn under(top: &Path, file: &Path) -> Option<String> {
    let inner = py::resolve(file);
    let inner = inner.strip_prefix(py::resolve(top)).ok()?;
    Some(
        inner
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// The first 200 characters of git's complaint.
fn git_failure(out: &git::Output) -> String {
    let said = py_strip(&out.stderr);
    let said = if said.is_empty() {
        py_strip(&out.stdout)
    } else {
        said
    };
    format!(
        "git commit failed: {}",
        said.chars().take(200).collect::<String>()
    )
}

/// Commits the plan file, `hex.md` and its lesson archive on the feature branch (`plan.commit`).
/// Returns the envelope; `ok` is false on a refusal.
#[must_use]
pub(crate) fn commit(root: &Path, path: Option<&str>) -> Map<String, Value> {
    let mut res = Map::new();
    for (key, value) in [
        ("ok", Value::Bool(false)),
        ("command", Value::from("plan commit")),
        ("plan", Value::Null),
        ("branch", Value::Null),
        ("committed", Value::Array(Vec::new())),
        ("skipped", Value::Array(Vec::new())),
        ("sha", Value::Null),
    ] {
        res.insert(key.to_owned(), value);
    }
    let refuse = |mut res: Map<String, Value>, why: String| {
        res.insert("error".to_owned(), Value::from(why));
        res
    };
    let top = git::is_git(root).then(|| git::toplevel(root)).flatten();
    let Some(top) = top else {
        return refuse(res, "not inside a git work tree".to_owned());
    };
    let branch = git::current_branch(root);
    res.insert("branch".to_owned(), Value::from(branch.clone()));
    let Some(branch) = branch else {
        return refuse(
            res,
            "HEAD is detached: there is no feature branch to commit onto".to_owned(),
        );
    };
    if branch == "main"
        || branch == "master"
        || refs::trunk(root, "origin").as_deref() == Some(&branch)
    {
        return refuse(
            res,
            format!(
                "`{branch}` is the trunk: hex commits its artifacts on the feature branch only"
            ),
        );
    }
    if refs::armed_for(root, &branch) {
        return refuse(
            res,
            format!(
                "an armed backup ref `backup/{branch}-pre-finalize` holds this branch: /hex-finalize owns it"
            ),
        );
    }
    let mut wanted = Vec::new();
    if let Some(named) = path {
        let file = resolve(root, Path::new(named));
        if !file.is_file() || plan_status(&read(&file)).line.is_none() {
            return refuse(
                res,
                format!("{named} is not a plan file (no `- State:` line in its first 40 lines)"),
            );
        }
        let Some(inner) = under(&top, &file) else {
            return refuse(res, format!("{named} is outside the repository"));
        };
        res.insert("plan".to_owned(), Value::from(inner.as_str()));
        wanted.push(inner);
    }
    let memory = find_memory(root);
    let archive = memory
        .as_ref()
        .map(|file| file.with_file_name(ARCHIVE))
        .filter(|file| file.is_file())
        .and_then(|file| under(&top, &file));
    let memory = memory.and_then(|file| under(&top, &file));
    // A project that keeps `hex.md` out of git keeps its lessons out too.
    let versioned = memory.as_deref().is_some_and(|file| tracked(root, file));
    wanted.extend(memory);
    wanted.extend(archive.clone());
    stage_and_commit(root, res, &wanted, archive.as_deref().filter(|_| versioned))
}

fn tracked(root: &Path, rel_path: &str) -> bool {
    git::run(root, &["ls-files", "--error-unmatch", "--", rel_path]).success()
}

/// Sorts `wanted` into skipped and taken paths, then commits the taken ones and nothing else that is
/// staged. An untracked path is taken only when it is `archive`, which hex itself creates.
fn stage_and_commit(
    root: &Path,
    mut res: Map<String, Value>,
    wanted: &[String],
    archive: Option<&str>,
) -> Map<String, Value> {
    let mut take: Vec<&str> = Vec::new();
    let mut skipped = Vec::new();
    let mut new: Option<&str> = None;
    for rel_path in wanted {
        let status = [
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            rel_path,
        ];
        // An ignored file has no status line, so it is not dirty.
        let dirty = !py_strip(&git::run(root, &status).stdout).is_empty();
        let reason = match (tracked(root, rel_path), dirty) {
            (false, true) if archive == Some(rel_path) => {
                new = archive;
                None
            }
            (false, _) => Some("untracked: stays uncommitted"),
            (true, false) => Some("unchanged"),
            (true, true) => None,
        };
        match reason {
            Some(why) => skipped.push(serde_json::json!({"path": rel_path, "reason": why})),
            None => take.push(rel_path),
        }
    }
    res.insert("skipped".to_owned(), Value::Array(skipped));
    res.insert("ok".to_owned(), Value::Bool(true));
    if take.is_empty() {
        return res;
    }
    let mut args = vec!["commit", "--no-verify", "-q", "-m", COMMIT_MESSAGE, "--"];
    args.extend(take.iter().copied());
    // `git commit -- <path>` needs the path in the index; its content comes from the work tree.
    let known = new.map(|path| git::run(root, &["add", "--intent-to-add", "--", path]));
    let out = match known {
        Some(failed) if !failed.success() => failed,
        _ => git::run(root, &args),
    };
    if !out.success() {
        if let Some(path) = new {
            // A failed undo only leaves the path known to git, so the next run commits it.
            let _ = git::run(root, &["update-index", "--force-remove", "--", path]);
        }
        res.insert("ok".to_owned(), Value::Bool(false));
        res.insert("error".to_owned(), Value::from(git_failure(&out)));
        return res;
    }
    let sha = py_strip(&git::run(root, &["rev-parse", "HEAD"]).stdout).to_owned();
    res.insert("committed".to_owned(), Value::from(take));
    res.insert("sha".to_owned(), Value::from(sha));
    res
}

/// A pipeline the review could not land, and what blocks it.
#[derive(Debug, Clone)]
pub(crate) struct Stranded {
    pub(crate) id: String,
    pub(crate) blocked_by: Vec<String>,
}

/// What [`review_write`] did.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviewWrite {
    pub(crate) plan: String,
    pub(crate) from: Option<String>,
    pub(crate) to: Option<String>,
    /// The fields written, `State: x`, `Next: y`, `Reviewed: z`.
    pub(crate) wrote: Vec<String>,
    /// Why nothing, or less than expected, was written.
    pub(crate) note: Option<String>,
}

/// Sets `- <key>:` inside the first 40 lines, else inserts it after the `after`
/// field's line (or the State line).
fn set_field(lines: &mut Vec<String>, key: &str, value: &str, after: &str) {
    let new = format!("- {:<9} {value}\n", format!("{key}:"));
    let at = |name: &str| {
        let field = re(&format!(r"^-\s+{name}:"));
        lines.iter().take(40).position(|l| field.is_match(l))
    };
    let existing = at(key);
    let anchor = at(after).or_else(|| at("State"));
    if let Some(slot) = existing.and_then(|i| lines.get_mut(i)) {
        *slot = new;
    } else if existing.is_none()
        && let Some(i) = anchor
    {
        lines.insert(i + 1, new);
    }
}

/// Moves a reviewed plan along its verdict and records `Next:` and `Reviewed:`
/// (`plan.review_write`). `fix_round` is true on a fix-round re-review.
#[must_use]
pub(crate) fn review_write(
    root: &Path,
    path: &Path,
    verdict: &str,
    head: &str,
    fix_round: bool,
    stranded: &[Stranded],
    waiting: &[String],
) -> ReviewWrite {
    let file = resolve(root, path);
    let mut res = ReviewWrite {
        plan: rel(root, &file),
        from: None,
        to: None,
        wrote: Vec::new(),
        note: None,
    };
    if !file.is_file() {
        res.note = Some("plan file not found: nothing written".to_owned());
        return res;
    }
    let text = read_exact(&file);
    let from = plan_status(&text).state;
    res.from.clone_from(&from);
    res.to.clone_from(&from);
    if !matches!(from.as_deref(), Some("executing" | "review")) {
        res.note = Some(format!(
            "State is {}, not executing or review: nothing written",
            from.as_deref().unwrap_or("None")
        ));
        return res;
    }
    if from.as_deref() == Some("executing") {
        let moved = transition(root, path, "review");
        if let Some(error) = moved.error {
            res.note = Some(format!("State executing -> review refused: {error}"));
            return res;
        }
    }
    let federated = pipeline_table(&text).is_some_and(|t| t.columns.iter().any(|c| c == "Repo"));
    let approve = verdict == "Approve";
    let reviewed = !head.is_empty() && (approve || !fix_round);
    let (to, next) = if approve && !(stranded.is_empty() && waiting.is_empty()) {
        let blocked: Vec<String> = stranded
            .iter()
            .map(|s| format!("{} blocked by {}", s.id, s.blocked_by.join("+")))
            .collect();
        let sets: Vec<String> = [("stranded", blocked), ("waiting", waiting.to_vec())]
            .iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(set, items)| format!("the {set} set is not empty ({})", items.join(", ")))
            .collect();
        res.note = Some(format!("{}: State stays review", sets.join("; ")));
        ("review", None)
    } else if approve {
        if federated {
            ("landing", Some(format!("/hex-execute {}", res.plan)))
        } else {
            ("done", Some("none".to_owned()))
        }
    } else {
        ("executing", Some(format!("/hex-execute {}", res.plan)))
    };
    res.to = Some(to.to_owned());
    if to != "review" {
        let moved = transition(root, path, to);
        if let Some(error) = moved.error {
            res.to = Some("review".to_owned());
            res.note = Some(format!("State review -> {to} refused: {error}"));
            return res;
        }
    }
    res.wrote.push(format!("State: {to}"));
    let mut lines: Vec<String> = split_keepends(&read_exact(&file))
        .into_iter()
        .map(str::to_owned)
        .collect();
    if let Some(next) = next {
        set_field(&mut lines, "Next", &next, "State");
        res.wrote.push(format!("Next: {next}"));
    }
    if reviewed {
        set_field(&mut lines, "Reviewed", head, "Next");
        res.wrote.push(format!("Reviewed: {head}"));
    }
    if let Err(error) = write_atomic(&file, &lines.concat()) {
        res.note = Some(error);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testutil::{commit as make_commit, g, init, put};
    use std::path::PathBuf;

    const PLAN: &str = "# Plan\n\n## Status\n\n- State:   executing   <!-- c -->\n- Tier: high\n\n";

    fn plan(dir: &Path, text: &[u8]) -> PathBuf {
        let file = dir.join("p.md");
        std::fs::write(&file, text).expect("write");
        file
    }

    fn state_of(file: &Path) -> String {
        plan_status(&read_exact(file)).state.unwrap_or_default()
    }

    #[test]
    fn write_atomic_round_trips_invalid_bytes_and_keeps_mode_and_link() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = plan(dir.path(), b"a\xff\xfeb\n");
        assert_eq!(encode_exact(&read_exact(&file)), b"a\xff\xfeb\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).expect("chmod");
            let link = dir.path().join("link.md");
            std::os::unix::fs::symlink(&file, &link).expect("symlink");
            write_atomic(&link, "new\u{e9}\n").expect("write");
            assert!(link.is_symlink());
            assert_eq!(
                std::fs::metadata(&file).expect("meta").permissions().mode() & 0o777,
                0o640
            );
        }
        write_atomic(&file, &read_exact(&file)).expect("write");
        assert!(std::fs::read(&file).expect("read").len() > 3);
        let left = std::fs::read_dir(dir.path()).expect("ls").count();
        // link.md exists only where the symlink block above ran.
        let expected = if cfg!(unix) { 2 } else { 1 };
        assert_eq!(
            left, expected,
            "p.md (and link.md on Unix) only, no temp file"
        );
    }

    #[test]
    fn write_atomic_failure_leaves_nothing_behind() {
        let dir = tempfile::tempdir().expect("tempdir");
        let gone = dir.path().join("none").join("p.md");
        let error = write_atomic(&gone, "x").expect_err("no parent");
        assert!(error.starts_with("write failed: "), "{error}");
        assert_eq!(std::fs::read_dir(dir.path()).expect("ls").count(), 0);
    }

    #[test]
    fn transition_follows_legal_edges_and_keeps_the_rest_of_the_line() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = plan(dir.path(), PLAN.as_bytes());
        let ok = transition(dir.path(), &file, "review");
        assert!(ok.ok && ok.changed, "{ok:?}");
        assert_eq!(ok.legal, ["executing", "done"]);
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(text.contains("- State:   review   <!-- c -->\n"), "{text}");
        let same = transition(dir.path(), &file, "review");
        assert!(same.ok && !same.changed);
        let bad = transition(dir.path(), &file, "planning");
        assert_eq!(
            bad.error.as_deref(),
            Some("illegal move review -> planning; legal from review: executing, done")
        );
        let unknown = transition(dir.path(), &file, "x");
        assert_eq!(
            unknown.error.as_deref(),
            Some(
                "unknown state 'x'; states: planning, plan-approved, executing, review, landing, done"
            )
        );
    }

    #[test]
    fn transition_refuses_a_missing_file_and_a_plan_without_state() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = transition(dir.path(), Path::new("gone.md"), "done");
        assert_eq!(missing.error.as_deref(), Some("plan file not found"));
        let file = plan(dir.path(), b"# nothing\n");
        let none = transition(dir.path(), &file, "done");
        assert!(
            none.error
                .as_deref()
                .is_some_and(|e| e.starts_with("no `- State:`"))
        );
        assert_eq!(none.to_map()["from"], Value::Null);
    }

    #[test]
    fn transition_keeps_invalid_bytes_elsewhere_in_the_plan() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut bytes = PLAN.as_bytes().to_vec();
        bytes.extend_from_slice(b"raw \xc3\x28 end\r\n");
        let file = plan(dir.path(), &bytes);
        assert!(transition(dir.path(), &file, "review").changed);
        let after = std::fs::read(&file).expect("read");
        assert!(after.ends_with(b"raw \xc3\x28 end\r\n"));
    }

    #[test]
    fn federated_review_lands_through_landing() {
        assert_eq!(legal("review", true), ["executing", "landing"]);
        assert_eq!(legal("review", false), ["executing", "done"]);
        assert_eq!(legal("done", false).len(), 0);
    }

    #[test]
    fn review_write_approves_to_done_and_records_next_and_reviewed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = plan(dir.path(), PLAN.as_bytes());
        let res = review_write(dir.path(), &file, "Approve", "abc123", false, &[], &[]);
        assert_eq!(res.to.as_deref(), Some("done"));
        assert_eq!(res.wrote, ["State: done", "Next: none", "Reviewed: abc123"]);
        assert_eq!(res.note, None);
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(
            text.contains(
                "- State:   done   <!-- c -->\n- Next:     none\n- Reviewed: abc123\n- Tier: high"
            ),
            "{text}"
        );
    }

    #[test]
    fn review_write_rejects_back_to_executing_and_skips_reviewed_in_a_fix_round() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = plan(dir.path(), PLAN.as_bytes());
        let res = review_write(dir.path(), &file, "Request changes", "abc", true, &[], &[]);
        assert_eq!(res.to.as_deref(), Some("executing"));
        assert_eq!(state_of(&file), "executing");
        assert_eq!(res.wrote.len(), 2);
        assert!(res.wrote[1].starts_with("Next: /hex-execute "));
    }

    #[test]
    fn review_write_keeps_review_while_a_pipeline_is_stranded() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = plan(dir.path(), PLAN.as_bytes());
        let stranded = [Stranded {
            id: "P2".to_owned(),
            blocked_by: vec!["P1".to_owned(), "P3".to_owned()],
        }];
        let res = review_write(dir.path(), &file, "Approve", "", false, &stranded, &[]);
        assert_eq!(res.to.as_deref(), Some("review"));
        assert_eq!(
            res.note.as_deref(),
            Some("the stranded set is not empty (P2 blocked by P1+P3): State stays review")
        );
        assert_eq!(state_of(&file), "review");
    }

    #[test]
    fn review_write_refuses_a_missing_plan_and_a_finished_one() {
        let dir = tempfile::tempdir().expect("tempdir");
        let gone = review_write(
            dir.path(),
            Path::new("gone.md"),
            "Approve",
            "",
            false,
            &[],
            &[],
        );
        assert_eq!(
            gone.note.as_deref(),
            Some("plan file not found: nothing written")
        );
        let file = plan(dir.path(), b"- State: done\n");
        let done = review_write(dir.path(), &file, "Approve", "", false, &[], &[]);
        assert_eq!(
            done.note.as_deref(),
            Some("State is done, not executing or review: nothing written")
        );
    }

    #[test]
    fn split_keepends_keeps_every_terminator() {
        assert_eq!(
            split_keepends("a\r\nb\rc\u{2028}d"),
            ["a\r\n", "b\r", "c\u{2028}", "d"]
        );
    }

    /// A feature branch with a committed `hex.md` that has an edit, and an untracked archive beside it.
    fn with_archive() -> (tempfile::TempDir, impl Fn(&[&str]) -> String) {
        let dir = init();
        let root = dir.path().to_path_buf();
        put(&root, MEMORY, "# hex\n");
        make_commit(&root, "memory");
        let git = move |args: &[&str]| g(&root, args);
        git(&["switch", "-q", "-c", "feature"]);
        put(dir.path(), MEMORY, "# hex\n\n## Memory\n");
        put(dir.path(), LESSONS, "- one\n");
        (dir, git)
    }

    const MEMORY: &str = ".agents/memory/hex.md";
    const LESSONS: &str = ".agents/memory/hex-archive.md";

    #[test]
    fn commit_takes_the_lesson_archive_from_its_first_line_on_and_nothing_else() {
        let (dir, git) = with_archive();
        put(dir.path(), ".agents/memory/notes.md", "private\n");
        put(dir.path(), "staged.txt", "x\n");
        git(&["add", "staged.txt"]);
        let res = commit(dir.path(), None);
        assert_eq!(res["committed"], serde_json::json!([MEMORY, LESSONS]));
        let named = |args: &[&str]| -> Vec<String> {
            let mut lines: Vec<String> = git(args).lines().map(str::to_owned).collect();
            lines.sort();
            lines
        };
        let in_head = ["show", "--name-only", "--format=", "HEAD"];
        assert_eq!(named(&in_head), [LESSONS, MEMORY]);
        assert_eq!(git(&["show", &format!("HEAD:{LESSONS}")]).trim(), "- one");
        assert_eq!(
            named(&["status", "--porcelain", "--untracked-files=all"]),
            ["?? .agents/memory/notes.md", "A  staged.txt"]
        );
        put(dir.path(), LESSONS, "- one\n- two\n");
        assert_eq!(
            commit(dir.path(), None)["committed"],
            serde_json::json!([LESSONS])
        );
        assert_eq!(named(&in_head), [LESSONS]);
    }

    #[test]
    fn commit_leaves_the_archive_out_where_git_ignores_it_or_does_not_hold_the_memory_file() {
        let left_out = |dir: &Path| {
            let res = commit(dir, None);
            assert_eq!(res["ok"], Value::Bool(true));
            let skipped = res["skipped"].as_array().expect("a list").clone();
            assert!(skipped.contains(
                &serde_json::json!({"path": LESSONS, "reason": "untracked: stays uncommitted"})
            ));
        };
        let (dir, _git) = with_archive();
        put(dir.path(), ".git/info/exclude", "hex-archive.md\n");
        left_out(dir.path());
        let (dir, git) = with_archive();
        git(&["rm", "-q", "--cached", MEMORY]);
        git(&["commit", "-q", "-m", "private memory"]);
        left_out(dir.path());
    }

    #[test]
    fn a_failed_commit_leaves_the_archive_untracked() {
        let (dir, git) = with_archive();
        // Git cannot move a branch whose ref is locked.
        put(dir.path(), ".git/refs/heads/feature.lock", "");
        assert_eq!(commit(dir.path(), None)["ok"], Value::Bool(false));
        assert!(
            git(&["status", "--porcelain", "--untracked-files=all"])
                .contains("?? .agents/memory/hex-archive.md")
        );
    }

    #[test]
    fn commit_outside_a_repository_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(".git"), "gitdir: /no/such/gitdir\n").expect("write");
        let res = commit(dir.path(), None);
        assert_eq!(res["ok"], Value::Bool(false));
        assert_eq!(res["error"], "not inside a git work tree");
    }
}
