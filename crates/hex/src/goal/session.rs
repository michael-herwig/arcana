//! The session file and the verbs that move it: `start`, `pause`, `resume`, `status`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::file::{self, GoalFile, Limits, ctl, dod_hash, lit, protected_set};
use super::needs::read_needs;
use super::queue_status::{Spend, Standing, queue_on};
use crate::cli::Ctx;
use crate::config::doors::one_way_doors;
use crate::envelope::{self, Outcome};
use crate::git;
use crate::invocation;
use crate::py::{py_strip, read_text, resolve};
use crate::queue::class::{default_doors, doors_sha};
use crate::report::Refusal;
use crate::rundir::{self, RunDir, RunDirError};

const SESSION_ENV: &str = "CLAUDE_CODE_SESSION_ID";

/// A session file's object, keys in file order.
pub(super) type Session = Map<String, Value>;

/// The session file of the repository whose worktree is `top`.
pub(super) fn session_path(top: &Path) -> Result<PathBuf, Refusal> {
    Ok(file::hex_dir(top)?.join("goal-session.json"))
}

/// Python's `value == 1`: the integer, its float and `true` all equal one.
pub(super) fn is_one(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::Bool(b)) => *b,
        _ => false,
    }
}

fn str_of<'a>(s: &'a Session, key: &str) -> &'a str {
    s.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn is_session(s: &Session) -> bool {
    let strings = |key: &str| s.get(key).is_some_and(Value::is_string);
    is_one(s.get("v"))
        && matches!(str_of(s, "state"), "running" | "paused" | "done")
        && ["session_id", "goal_file", "base", "dod_sha"]
            .iter()
            .all(|k| strings(k))
        && s.get("protected")
            .and_then(Value::as_array)
            .is_some_and(|a| a.iter().all(Value::is_string))
}

/// The session file's path and its v1 object, `None` when the file is absent.
pub(super) fn read_session(top: &Path) -> Result<(PathBuf, Option<Session>), Refusal> {
    let path = session_path(top)?;
    if !path.exists() {
        return Ok((path, None));
    }
    let parsed = std::fs::read(&path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    match parsed {
        Some(Value::Object(s)) if is_session(&s) => Ok((path, Some(s))),
        _ => Err(Refusal::new(
            format!(
                "{} is unreadable, not JSON, or not a v1 goal session",
                path.display()
            ),
            "remove it by hand",
        )),
    }
}

pub(super) fn write_session(path: &Path, s: &Session) -> Result<(), Refusal> {
    file::write_json(path, &Value::Object(s.clone()))
}

/// True for a running or paused session of `rel`.
fn live(s: Option<&Session>, rel: &str) -> bool {
    s.is_some_and(|s| {
        str_of(s, "goal_file") == rel && matches!(str_of(s, "state"), "running" | "paused")
    })
}

fn need_live(g: &GoalFile) -> Result<(PathBuf, Session), Refusal> {
    let (path, s) = read_session(&g.top)?;
    match s {
        Some(s) if live(Some(&s), &g.rel) => Ok((path, s)),
        _ => Err(Refusal::new(
            format!("no live goal session for {}", g.rel),
            format!("run {} goal start {} first", invocation::prefix(), g.rel),
        )),
    }
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// What `goal start` was asked for.
pub(super) struct StartOptions<'a> {
    pub(super) goal: &'a str,
    pub(super) session: Option<&'a str>,
    pub(super) rebind: bool,
    pub(super) unprotect: &'a [String],
}

/// Runs `hex goal start`.
pub(super) fn start(ctx: &Ctx, o: &StartOptions<'_>) -> Outcome {
    start_loop(ctx.root(), o).unwrap_or_else(|r| r.outcome("goal start"))
}

/// Refuses an `--unprotect` path the recorded permission answer did not accept.
fn check_accepted(g: &GoalFile, unprotect: &[String]) -> Result<(), Refusal> {
    if unprotect.is_empty() {
        return Ok(());
    }
    let accepted = strings(
        read_needs(&g.top, &g.rel)
            .and_then(|d| d.get("unprotect").cloned())
            .as_ref(),
    );
    let loose: Vec<&str> = unprotect
        .iter()
        .map(String::as_str)
        .filter(|u| {
            !accepted
                .iter()
                .any(|a| u == a || (a.ends_with('/') && u.starts_with(a.as_str())))
        })
        .collect();
    if loose.is_empty() {
        return Ok(());
    }
    Err(Refusal::new(
        format!(
            "--unprotect {} was not accepted in the recorded permission answer",
            loose.join(", ")
        ),
        format!(
            "run goal needs {} with the human's selection and --record, then paste its render",
            g.rel
        ),
    ))
}

/// Carries a live session of the same goal file into the new one, refusing another's.
fn take_over(
    s: &mut Session,
    old: &Session,
    prot: &[String],
    removed: &[String],
    rebind: bool,
) -> Result<(), Refusal> {
    if str_of(old, "goal_file") != str_of(s, "goal_file") {
        return Err(Refusal::new(
            format!("a live goal loop already runs {}", str_of(old, "goal_file")),
            "finish or pause it there; this goal file cannot take over",
        ));
    }
    if str_of(old, "session_id") != str_of(s, "session_id") && !rebind {
        return Err(Refusal::new(
            "the live loop belongs to another session",
            "pass --rebind to take it over",
        ));
    }
    for k in ["base", "dod_sha", "started"] {
        if let Some(v) = old.get(k) {
            s.insert(k.to_owned(), v.clone());
        }
    }
    // A re-run never loosens the set beyond what --unprotect names.
    let kept: BTreeSet<String> = prot
        .iter()
        .cloned()
        .chain(
            strings(old.get("protected"))
                .into_iter()
                .filter(|p| !removed.contains(p)),
        )
        .collect();
    s.insert("protected".to_owned(), json!(kept));
    if let Some(last) = old.get("last_check").filter(|v| !v.is_null()) {
        s.insert("last_check".to_owned(), last.clone());
    }
    Ok(())
}

/// The `one-way-doors` globs of the project, refusing a malformed key.
fn project_doors(g: &GoalFile) -> Result<Vec<String>, Refusal> {
    one_way_doors(&g.top).map_err(|e| {
        Refusal::new(
            format!("the Preferences key one-way-doors is malformed: {e}"),
            "fix it in .agents/memory/hex.md, then run goal start",
        )
    })
}

/// The queue keys of a new session: the flag, the door snapshot with its hash,
/// the recorded pre-authorisation and the goal's `Deadline:` and `Spend cap:`.
fn queue_keys(g: &GoalFile, globs: &[String]) -> Vec<(&'static str, Value)> {
    let doors = default_doors(globs);
    let rules: BTreeSet<&str> = doors
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|rule| rule["rule"].as_str())
        .collect();
    let recorded = read_needs(&g.top, &g.rel).and_then(|d| d.get("preauthorised").cloned());
    let preauthorised: Vec<String> = strings(recorded.as_ref())
        .into_iter()
        .filter(|rule| rules.contains(rule.as_str()))
        .collect();
    let mut keys = vec![
        ("queue", json!(1)),
        ("doors_sha", json!(doors_sha(&doors))),
        ("doors", doors),
        ("preauthorised", json!(preauthorised)),
    ];
    for (key, header) in [("deadline", "Deadline"), ("spend_cap", "Spend cap")] {
        if let Some(value) = file::header(&g.text, header) {
            keys.push((key, json!(value)));
        }
    }
    keys
}

/// Creates `<git common dir>/hex/queue/`, where the queue records live.
fn make_queue_dir(top: &Path) -> Result<(), Refusal> {
    let refuse = |e: RunDirError| {
        Refusal::new(
            format!("cannot create the queue directory: {e}"),
            "check the permissions of the git directory",
        )
    };
    let common = rundir::common_dir(top).map_err(refuse)?;
    RunDir::open(&common, true)
        .and_then(|dir| dir.mkdir(&["queue"]))
        .map_err(refuse)
}

fn start_loop(root: &Path, o: &StartOptions<'_>) -> Result<Outcome, Refusal> {
    let sid = o.session.map_or_else(
        || std::env::var(SESSION_ENV).unwrap_or_default(),
        str::to_owned,
    );
    if sid.is_empty() || sid.chars().count() > 200 || ctl(&sid) {
        return Err(Refusal::new(
            "no session id",
            format!("pass --session or set ${SESSION_ENV}"),
        ));
    }
    let g = file::load(root, o.goal)?;
    let (top, rel) = (&g.top, &g.rel);
    check_accepted(&g, o.unprotect)?;
    let blob = git::run(top, &["show", &format!("HEAD:{rel}")]);
    if !blob.success()
        || !py_strip(&git::run(top, &["status", "--porcelain", "--", &lit(rel)]).stdout).is_empty()
    {
        return Err(Refusal::new(
            format!("{rel} is not committed"),
            "commit the goal file first, then run goal start",
        ));
    }
    let (path, old) = read_session(top)?;
    let old = old.filter(|s| str_of(s, "state") != "done");
    let earlier = match &old {
        Some(s) if str_of(s, "goal_file") == rel => strings(s.get("unprotected")),
        _ => Vec::new(),
    };
    let asked: Vec<String> = o.unprotect.iter().cloned().chain(earlier).collect();
    let (prot, dropped, removed) = protected_set(top, rel, &g.text, &asked)?;
    let head = git::run(top, &["rev-parse", "HEAD"]);
    let globs = project_doors(&g)?;
    let mut s = Session::new();
    for (k, v) in [
        ("v", json!(1)),
        ("session_id", json!(sid)),
        ("goal_file", json!(rel)),
        ("state", json!("running")),
        ("protected", json!(prot)),
        ("base", json!(py_strip(&head.stdout))),
        ("dod_sha", json!(dod_hash(&blob.stdout))),
        ("started", json!(file::stamp())),
    ] {
        s.insert(k.to_owned(), v);
    }
    for (k, v) in queue_keys(&g, &globs) {
        s.insert(k.to_owned(), v);
    }
    if let Some(old) = old {
        take_over(&mut s, &old, &prot, &removed, o.rebind)?;
    }
    if !removed.is_empty() {
        s.insert("unprotected".to_owned(), json!(removed));
    }
    make_queue_dir(top)?;
    write_session(&path, &s)?;
    if globs.is_empty() {
        envelope::warn(
            "warning: the Preferences key one-way-doors is not set, so no project path counts as a public interface; add it to .agents/memory/hex.md",
        );
    }
    let mut lines = vec![
        format!(
            "started: {} (base {})",
            rel,
            str_of(&s, "base").chars().take(12).collect::<String>()
        ),
        format!("session file: {}", path.display()),
        format!("protected: {}", join_or_none(&strings(s.get("protected")))),
    ];
    if !dropped.is_empty() {
        lines.push(format!(
            "dropped (hold the goal file): {}",
            dropped.join(", ")
        ));
    }
    let mut result = Map::new();
    for (k, v) in [
        ("ok", json!(true)),
        ("command", json!("goal start")),
        ("session_file", json!(path.to_string_lossy())),
        ("session", Value::Object(s)),
        ("dropped", json!(dropped)),
        ("unprotected", json!(removed)),
    ] {
        result.insert(k.to_owned(), v);
    }
    Ok(Outcome::envelope(result, lines))
}

fn join_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_owned()
    } else {
        items.join(", ")
    }
}

fn moved(command: &str, s: Session, line: String) -> Outcome {
    let mut result = Map::new();
    result.insert("ok".to_owned(), json!(true));
    result.insert("command".to_owned(), json!(command));
    result.insert("session".to_owned(), Value::Object(s));
    Outcome::envelope(result, vec![line])
}

/// Runs `hex goal pause`.
pub(super) fn pause(ctx: &Ctx, goal: &str, wake: &str) -> Outcome {
    let run = || {
        let wake = py_strip(wake);
        if wake.is_empty() || ctl(wake) {
            return Err(Refusal::new(
                "--wake is empty",
                "name what wakes the loop, or pass `none: human must resume`",
            ));
        }
        let g = file::load(ctx.root(), goal)?;
        let (path, mut s) = need_live(&g)?;
        s.insert("state".to_owned(), json!("paused"));
        s.insert("wake".to_owned(), json!(wake));
        write_session(&path, &s)?;
        let line = format!("paused: {} (wake: {wake})", g.rel);
        Ok(moved("goal pause", s, line))
    };
    run().unwrap_or_else(|r: Refusal| r.outcome("goal pause"))
}

/// Runs `hex goal resume`.
pub(super) fn resume(ctx: &Ctx, goal: &str) -> Outcome {
    let run = || {
        let g = file::load(ctx.root(), goal)?;
        let (path, mut s) = need_live(&g)?;
        s.insert("state".to_owned(), json!("running"));
        s.shift_remove("wake");
        write_session(&path, &s)?;
        let line = format!("resumed: {}", g.rel);
        Ok(moved("goal resume", s, line))
    };
    run().unwrap_or_else(|r: Refusal| r.outcome("goal resume"))
}

/// Runs `hex goal status`.
pub(super) fn status(ctx: &Ctx, goal: Option<&str>) -> Outcome {
    try_status(ctx.root(), goal).unwrap_or_else(|r: Refusal| r.outcome("goal status"))
}

/// The goal file's path and text: the named goal's, else the session's.
fn status_goal(
    root: &Path,
    top: &Path,
    goal: Option<&str>,
    s: Option<&Session>,
) -> Result<Option<(String, String)>, Refusal> {
    if let Some(goal) = goal.filter(|g| !g.is_empty()) {
        let g = file::load(root, goal)?;
        return Ok(Some((g.rel, g.text)));
    }
    let Some(rel) = s.map(|s| str_of(s, "goal_file")) else {
        return Ok(None);
    };
    Ok(read_text(&resolve(top).join(rel))
        .ok()
        .map(|text| (rel.to_owned(), text)))
}

fn try_status(root: &Path, goal: Option<&str>) -> Result<Outcome, Refusal> {
    let Some(top) = git::toplevel(root) else {
        return Err(Refusal::new(
            format!("{} is not inside a git repository", root.display()),
            format!("run {} inside the repository", crate::invocation::prefix()),
        ));
    };
    let (_, s) = read_session(&top)?;
    let named = status_goal(root, &top, goal, s.as_ref())?;
    let text = named.as_ref().map(|(_, text)| text.as_str());
    let limits = text.map(Limits::of);
    let spend = Spend::of(&top, s.as_ref(), text)?;
    let standing = s
        .as_ref()
        .filter(|s| queue_on(s))
        .map(|s| {
            let rel = named
                .as_ref()
                .map_or_else(|| str_of(s, "goal_file"), |(rel, _)| rel.as_str());
            Standing::read(&top, rel)
        })
        .transpose()?;
    let mut lines = Vec::new();
    if let Some((standing, spend)) = standing.as_ref().zip(spend.as_ref()) {
        lines.push(standing.line(spend));
    }
    if let Some(l) = limits.as_ref().filter(|l| l.passed) {
        lines.push(format!(
            "DEADLINE PASSED: {}",
            l.deadline.as_deref().unwrap_or_default()
        ));
    }
    match &s {
        Some(s) => lines.extend(
            file::dumps(&Value::Object(s.clone()))
                .lines()
                .map(str::to_owned),
        ),
        None => lines.push("no goal session".to_owned()),
    }
    let blank = Limits {
        budget: None,
        deadline: None,
        passed: false,
        parsed: false,
    };
    let tail = limits.as_ref().unwrap_or(&blank);
    lines.extend(tail.tail(spend.as_ref().map(Spend::line)));
    let mut result = Map::new();
    for (k, v) in [
        ("ok", json!(true)),
        ("command", json!("goal status")),
        ("session", s.map_or(Value::Null, Value::Object)),
        (
            "budget",
            json!(limits.as_ref().and_then(|l| l.budget.clone())),
        ),
        (
            "deadline",
            json!(limits.as_ref().and_then(|l| l.deadline.clone())),
        ),
        (
            "deadline_passed",
            json!(limits.as_ref().is_some_and(|l| l.passed)),
        ),
        (
            "spend",
            spend
                .as_ref()
                .map_or_else(|| json!("not measured"), Spend::to_json),
        ),
    ] {
        result.insert(k.to_owned(), v);
    }
    for (k, v) in standing.iter().flat_map(Standing::keys) {
        result.insert(k.to_owned(), v);
    }
    Ok(Outcome::envelope(result, lines))
}
