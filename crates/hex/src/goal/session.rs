//! The session files, one per worktree (`adr_0036`), and the verbs that move them:
//! `start`, `pause`, `resume`, `status`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::file::{self, GoalFile, Limits, ctl, dod_hash, lit, protected_set};
use super::permissions::Permissions;
use super::queue_status::{Spend, Standing, queue_on};
use crate::cli::Ctx;
use crate::config::doors::one_way_doors;
use crate::envelope::{self, Outcome};
use crate::git;
use crate::invocation;
use crate::py::{py_strip, read_text, repr, resolve};
use crate::queue::class::{default_doors, doors_sha};
use crate::queue::session as slots;
use crate::report::Refusal;
use crate::rundir::{self, RunDir, RunDirError};

const SESSION_ENV: &str = "CLAUDE_CODE_SESSION_ID";

/// The lock every writer of a session holds from its read to its last write.
const LOCK: &str = "goal-session.lock";

/// A session file's object, keys in file order.
pub(super) type Session = Map<String, Value>;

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

/// The v1 object `bytes` hold, if they hold one.
fn parse(bytes: &[u8]) -> Option<Session> {
    match serde_json::from_slice(bytes) {
        Ok(Value::Object(s)) if is_session(&s) => Some(s),
        _ => None,
    }
}

fn unreadable(path: &Path) -> Refusal {
    Refusal::new(
        format!(
            "{} is unreadable, not JSON, or not a v1 goal session",
            path.display()
        ),
        "remove it by hand",
    )
}

/// The v1 object of the session file at `path`, `None` when the file is absent.
fn read_at(path: &Path) -> Result<Option<Session>, Refusal> {
    if !path.exists() {
        return Ok(None);
    }
    let parsed = std::fs::read(path).ok().and_then(|bytes| parse(&bytes));
    parsed.map(Some).ok_or_else(|| unreadable(path))
}

/// One worktree's session file.
pub(super) struct Slot {
    path: PathBuf,
    worktree: PathBuf,
    /// `None`: this worktree has no file, or another's does not read.
    session: Option<Session>,
}

/// The session files as the goal verbs see them.
pub(super) struct Loops {
    own: Slot,
    others: Vec<Slot>,
    /// The main checkout's session file.
    main: PathBuf,
}

impl Loops {
    /// Reads every slot; only an unreadable file of the worktree `top` is an error.
    pub(super) fn read(top: &Path) -> Result<Self, Refusal> {
        let out = git::run(
            top,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
                "--git-dir",
            ],
        );
        let mut dirs = py_strip(&out.stdout).lines().map(git::native_path);
        let (true, Some(common), Some(git_dir)) = (out.success(), dirs.next(), dirs.next()) else {
            return Err(Refusal::new(
                "cannot find the git common directory",
                "use git 2.31 or newer",
            ));
        };
        let path = git_dir.join("hex").join("goal-session.json");
        let real = |p: &Path| dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let mine = real(&path);
        let others = slots::slots(&common)
            .into_iter()
            .filter(|slot| !slot.orphaned && real(&slot.path) != mine)
            .map(|slot| Slot {
                session: slot
                    .session
                    .ok()
                    .and_then(|_| read_at(&slot.path).ok().flatten()),
                path: slot.path,
                worktree: slot.worktree,
            })
            .collect();
        let own = Slot {
            session: read_at(&path)?,
            path,
            worktree: top.to_path_buf(),
        };
        let main = common.join("hex").join("goal-session.json");
        Ok(Self { own, others, main })
    }

    /// Every running or paused session, this worktree's first.
    fn live(&self) -> impl Iterator<Item = (&Slot, &Session)> {
        std::iter::once(&self.own)
            .chain(&self.others)
            .filter_map(|slot| slot.session.as_ref().map(|s| (slot, s)))
            .filter(|(_, s)| is_live(s))
    }

    /// The worktree the session of `rel` belongs to, when it is another one than this.
    /// A keyless session in the main slot is an older binary's and may run in any.
    pub(super) fn elsewhere(&self, rel: &str) -> Option<String> {
        let (path, s) = self.named(rel)?;
        if path == self.own.path || (path == self.main && !s.contains_key("worktree")) {
            return None;
        }
        let slot = self.others.iter().find(|slot| slot.path == path)?;
        Some(shown(&slot.worktree.to_string_lossy()))
    }

    /// The live loops beside the reported one, as `status` lists them.
    fn others_than(&self, reported: Option<&Path>, lines: &mut Vec<String>) -> Vec<Value> {
        self.live()
            .filter(|(slot, _)| reported != Some(slot.path.as_path()))
            .map(|(slot, s)| {
                let (goal, state) = (str_of(s, "goal_file"), str_of(s, "state"));
                let place = slot.worktree.to_string_lossy();
                lines.push(format!(
                    "other loop: {} ({state}, {})",
                    shown(goal),
                    shown(&place)
                ));
                json!({"goal_file": goal, "worktree": place, "state": state})
            })
            .collect()
    }

    /// The session of the goal file `rel` and its file: this worktree's live one,
    /// else the one live one elsewhere, else this worktree's done one.
    pub(super) fn named(&self, rel: &str) -> Option<(&Path, &Session)> {
        let of_rel = |s: &&Session| str_of(s, "goal_file") == rel;
        let own = self.own.session.as_ref().filter(of_rel);
        let mut live = self.live().filter(|(_, s)| of_rel(s));
        match (live.next(), live.next()) {
            (Some((slot, s)), next) if next.is_none() || slot.path == self.own.path => {
                Some((&slot.path, s))
            }
            _ => own.map(|s| (self.own.path.as_path(), s)),
        }
    }
}

/// A goal file or worktree path for a message: as it is, or quoted and escaped when
/// it holds a control character, which another loop's session file could.
fn shown(text: &str) -> String {
    if ctl(text) {
        repr(text)
    } else {
        text.to_owned()
    }
}

/// Takes the lock every writer of a session holds.
pub(super) fn lock(top: &Path) -> Result<std::fs::File, Refusal> {
    rundir::common_dir(top)
        .and_then(|common| RunDir::open(&common, true)?.lock(LOCK))
        .map_err(|e| {
            Refusal::new(
                format!("cannot lock the goal sessions: {e}"),
                "run the command again after the other hex command ended",
            )
        })
}

/// The session `goal check` read at `path`, read again under the lock; refused when
/// it went, moved, restarted, paused or resumed meanwhile.
pub(super) fn reread(
    top: &Path,
    rel: &str,
    path: &Path,
    first: &Session,
) -> Result<Session, Refusal> {
    let loops = Loops::read(top)?;
    let now = loops
        .named(rel)
        .filter(|(now, s)| {
            *now == path
                && ["session_id", "goal_file", "started"]
                    .iter()
                    .all(|k| s.get(*k) == first.get(*k))
        })
        .map(|(_, s)| s);
    match now {
        Some(s) if s.get("state") == first.get("state") => Ok(s.clone()),
        Some(s) if str_of(s, "state") == "paused" => Err(Refusal::new(
            "the loop was paused during the check",
            "resume it and check again",
        )),
        _ => Err(Refusal::new(
            format!("the goal session of {rel} changed while goal check ran"),
            format!("run {} goal check {rel} again", invocation::prefix()),
        )),
    }
}

pub(super) fn write_session(path: &Path, s: &Session) -> Result<(), Refusal> {
    file::write_json(path, &Value::Object(s.clone()))
}

/// True for a running or paused session.
pub(super) fn is_live(s: &Session) -> bool {
    matches!(str_of(s, "state"), "running" | "paused")
}

/// The lock, the file and the session of `g`'s live loop.
fn need_live(g: &GoalFile) -> Result<(std::fs::File, PathBuf, Session), Refusal> {
    let lock = lock(&g.top)?;
    match Loops::read(&g.top)?.named(&g.rel) {
        Some((path, s)) if is_live(s) => Ok((lock, path.to_path_buf(), s.clone())),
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
    pub(super) renew: bool,
}

/// Runs `hex goal start`.
pub(super) fn start(ctx: &Ctx, o: &StartOptions<'_>) -> Outcome {
    start_loop(ctx.root(), o).unwrap_or_else(|r| r.outcome("goal start"))
}

/// Carries a live session of the same goal file into the new one, refusing another's.
fn take_over(
    s: &mut Session,
    old: &Session,
    prot: &[String],
    removed: &[String],
    rebind: bool,
) -> Result<(), Refusal> {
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
    // A re-run never loosens the set beyond what § Permissions frees.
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

/// Refuses a start of `rel` by client `sid` that another live loop stands against.
fn conflicts(loops: &Loops, rel: &str, sid: &str, rebind: bool) -> Result<(), Refusal> {
    if let Some(slot) = loops.others.iter().find(|slot| slot.session.is_none()) {
        return Err(unreadable(&slot.path));
    }
    if let Some(own) = loops.own.session.as_ref().filter(|s| is_live(s))
        && str_of(own, "goal_file") != rel
    {
        return Err(Refusal::new(
            format!(
                "a live goal loop already runs {}",
                shown(str_of(own, "goal_file"))
            ),
            "finish or pause it there; this goal file cannot take over",
        ));
    }
    for (slot, s) in loops.live().filter(|(slot, _)| slot.path != loops.own.path) {
        let file = str_of(s, "goal_file");
        let (goal, place) = (shown(file), shown(&slot.worktree.to_string_lossy()));
        let (why, fix) = if file == rel {
            if rebind {
                continue;
            }
            (
                format!("a live goal loop of {rel} already runs in {place}"),
                "run goal start there, or pass --rebind to move it here",
            )
        } else if Path::new(file).file_stem() == Path::new(rel).file_stem() {
            (
                format!("the live goal loop of {goal} in {place} has the same goal slug"),
                "finish that loop, or rename this goal file",
            )
        } else if str_of(s, "session_id") == sid {
            (
                format!("this client session already runs the live loop of {goal} in {place}"),
                "finish it, or start this goal from another client session",
            )
        } else if !s.contains_key("worktree") {
            (
                format!("a live goal loop of an older hex runs {goal} and may run in any worktree"),
                "finish it, or run goal start --rebind for it in its worktree",
            )
        } else {
            continue;
        };
        return Err(Refusal::new(why, fix));
    }
    Ok(())
}

/// The live session a start carries on, and the files it leaves behind.
struct Carried {
    old: Option<Session>,
    /// The live files of this goal in other worktrees; only `--rebind` gets here with one.
    twins: Vec<PathBuf>,
    /// The first twin and its bytes, when this worktree runs no loop: it moves here.
    moving: Option<(PathBuf, Vec<u8>)>,
}

impl Carried {
    fn of(loops: &Loops, rel: &str) -> Result<Self, Refusal> {
        let twins: Vec<PathBuf> = loops
            .live()
            .filter(|(slot, s)| slot.path != loops.own.path && str_of(s, "goal_file") == rel)
            .map(|(slot, _)| slot.path.clone())
            .collect();
        let mut old = loops.own.session.clone().filter(is_live);
        let mut moving = None;
        if old.is_none()
            && let Some(source) = twins.first()
        {
            let bytes = std::fs::read(source).map_err(|_| unreadable(source))?;
            old = Some(parse(&bytes).ok_or_else(|| unreadable(source))?);
            moving = Some((source.clone(), bytes));
        }
        Ok(Self { old, twins, moving })
    }
}

/// Renames the session file `source` to `dest`, refused when it no longer holds `read`.
fn move_session(source: &Path, read: &[u8], dest: &Path) -> Result<(), Refusal> {
    if std::fs::read(source).ok().as_deref() != Some(read) {
        return Err(Refusal::new(
            format!("{} changed while goal start ran", source.display()),
            "run the command again",
        ));
    }
    dest.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::rename(source, dest))
        .map_err(|e| file::write_failed(&e))
}

/// The `one-way-doors` globs of the project, refusing a malformed key.
pub(super) fn project_doors(g: &GoalFile) -> Result<Vec<String>, Refusal> {
    one_way_doors(&g.top).map_err(|e| {
        Refusal::new(
            format!("the Preferences key one-way-doors is malformed: {e}"),
            "fix it in .agents/memory/hex.md, then run goal start",
        )
    })
}

/// The queue keys of a new session: the flag, the door snapshot with its hash,
/// the rules that need no decision and the goal's `Deadline:` and `Spend cap:`.
fn queue_keys(g: &GoalFile, globs: &[String], granted: &Permissions) -> Vec<(&'static str, Value)> {
    let doors = default_doors(globs);
    let mut keys = vec![
        ("queue", json!(1)),
        ("doors_sha", json!(doors_sha(&doors))),
        ("doors", doors),
        ("preauthorised", json!(granted.doors(globs))),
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

/// The session id to bind: the option, else the client's variable.
fn session_id(given: Option<&str>) -> Result<String, Refusal> {
    let sid = given.map_or_else(
        || std::env::var(SESSION_ENV).unwrap_or_default(),
        str::to_owned,
    );
    if sid.is_empty() {
        return Err(Refusal::new(
            "goal start runs inside the loop's client session, and this shell is not one",
            "paste the prompt /hex-loop printed into your client session; the loop runs this command and, by run rule 2, names its session",
        ));
    }
    if sid.chars().count() > 200 || ctl(&sid) {
        return Err(Refusal::new(
            "the session id is longer than 200 characters or holds a control character",
            "pass the client's own session id",
        ));
    }
    Ok(sid)
}

fn start_loop(root: &Path, o: &StartOptions<'_>) -> Result<Outcome, Refusal> {
    let sid = session_id(o.session)?;
    let g = file::load(root, o.goal)?;
    let (top, rel) = (&g.top, &g.rel);
    let blob = git::run(top, &["show", &format!("HEAD:{rel}")]);
    if !blob.success()
        || !py_strip(&git::run(top, &["status", "--porcelain", "--", &lit(rel)]).stdout).is_empty()
    {
        return Err(Refusal::new(
            format!("{rel} is not committed"),
            "commit the goal file first, then run goal start",
        ));
    }
    let _lock = lock(top)?;
    let loops = Loops::read(top)?;
    conflicts(&loops, rel, &sid, o.rebind)?;
    let path = loops.own.path.clone();
    let Carried { old, twins, moving } = Carried::of(&loops, rel)?;
    let approved = Permissions::approved(&g, old.as_ref(), o.renew)?;
    let (granted, ignored) = Permissions::of(&g.text).within(&approved);
    let freed = granted.ci(top);
    let (prot, dropped) = protected_set(top, rel, &g.text, &freed)?;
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
        ("worktree", json!(top.to_string_lossy())),
    ] {
        s.insert(k.to_owned(), v);
    }
    for (k, v) in queue_keys(&g, &globs, &granted) {
        s.insert(k.to_owned(), v);
    }
    granted.store(&mut s);
    if let Some(old) = old {
        take_over(&mut s, &old, &prot, &freed, o.rebind)?;
    }
    if !freed.is_empty() {
        s.insert("unprotected".to_owned(), json!(freed));
    }
    make_queue_dir(top)?;
    if let Some((source, bytes)) = &moving {
        move_session(source, bytes, &path)?;
    }
    write_session(&path, &s)?;
    // Two live files of one goal come from an older binary or by hand; one stays.
    for twin in twins.iter().skip(usize::from(moving.is_some())) {
        std::fs::remove_file(twin).map_err(|e| file::write_failed(&e))?;
    }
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
        granted.line(),
        format!("protected: {}", join_or_none(&strings(s.get("protected")))),
    ];
    if !dropped.is_empty() {
        lines.push(format!(
            "dropped (hold the goal file): {}",
            dropped.join(", ")
        ));
    }
    if !ignored.is_empty() {
        lines.push(format!(
            "not granted, because the approved prompt was printed without it: {}",
            ignored.join("; ")
        ));
    }
    let mut result = Map::new();
    for (k, v) in [
        ("ok", json!(true)),
        ("command", json!("goal start")),
        ("session_file", json!(path.to_string_lossy())),
        ("session", Value::Object(s)),
        ("dropped", json!(dropped)),
        ("unprotected", json!(freed)),
        ("not_granted", json!(ignored)),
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
        let (_lock, path, mut s) = need_live(&g)?;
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
        let (_lock, path, mut s) = need_live(&g)?;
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

/// The session `status` reports without a goal file that names one: the current
/// one, else this worktree's.
fn current_or_own<'a>(
    root: &Path,
    loops: &'a Loops,
) -> Result<Option<(&'a Path, &'a Session)>, Refusal> {
    let own = loops.own.session.as_ref();
    let current = match slots::current(root, slots::client_id().as_deref()) {
        Ok(found) => found.and_then(|s| loops.named(s.goal_file.as_deref()?)),
        // An unreadable file elsewhere matters only when there is nothing to report.
        Err(error) if own.is_none() => return Err(Refusal::new(error.0, "remove it by hand")),
        Err(_) => None,
    };
    Ok(current.or_else(|| own.map(|s| (loops.own.path.as_path(), s))))
}

fn try_status(root: &Path, goal: Option<&str>) -> Result<Outcome, Refusal> {
    let Some(top) = git::toplevel(root) else {
        return Err(Refusal::new(
            format!("{} is not inside a git repository", root.display()),
            format!("run {} inside the repository", crate::invocation::prefix()),
        ));
    };
    let loops = Loops::read(&top)?;
    let given = goal
        .filter(|g| !g.is_empty())
        .map(|g| file::load(root, g))
        .transpose()?;
    let picked = match given.as_ref().and_then(|g| loops.named(&g.rel)) {
        Some(found) => Some(found),
        None => current_or_own(root, &loops)?,
    };
    let reported = picked.map(|(path, _)| path);
    let s = picked.map(|(_, s)| s.clone());
    // The goal file's path and text: the named goal's, else the session's.
    let named = match given {
        Some(g) => Some((g.rel, g.text)),
        None => s.as_ref().and_then(|s| {
            let rel = str_of(s, "goal_file");
            let text = read_text(&resolve(&top).join(rel)).ok()?;
            Some((rel.to_owned(), text))
        }),
    };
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
    let others = loops.others_than(reported, &mut lines);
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
    if !others.is_empty() {
        result.insert("other_loops".to_owned(), Value::Array(others));
    }
    Ok(Outcome::envelope(result, lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebind_refuses_a_changed_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (source, dest) = (dir.path().join("source"), dir.path().join("hex/dest"));
        std::fs::write(&source, "new").expect("write");
        assert!(move_session(&source, b"old", &dest).is_err());
        assert_eq!(std::fs::read(&source).expect("source"), b"new");
        assert!(!dest.exists());
        assert!(move_session(&source, b"new", &dest).is_ok());
        assert!(!source.exists());
        assert_eq!(std::fs::read(&dest).expect("dest"), b"new");
    }
}
