//! `mine`: Claude Code transcripts into `source: trajectory` entries.
//!
//! Cost is tool-busy time: parallel calls add up and background commands
//! undercount. The state file is machine-local, so another machine's
//! transcripts are mined there, and `written` grows with every entry mined.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::Die;
use super::entry::{MAX_DEPTH, instant, nesting};
use super::num::{float, round, trunc};
use super::paths::{self, Paths};
use super::scan::{Scan, Total, read_records, scan};
use super::seed::sha8;
use super::store::{self, dump, emit, io_die, publish};
use super::thresholds::Thresholds;
use crate::fsutil;
use crate::py::re;

static SESSION: LazyLock<Regex> = LazyLock::new(|| re(r"\A[A-Za-z0-9-]{1,64}\z"));

/// The miner's memory: per transcript its mtime and unsettled totals, and the entries it wrote.
#[derive(Debug, Default)]
pub(super) struct State {
    files: Map<String, Value>,
    pub(super) written: Vec<String>,
}

/// `<inbox>/.mine-state.json`, `State::default()` when it is missing, a symlink or unusable.
pub(super) fn load_state(inbox: &Path) -> State {
    let path = inbox.join(".mine-state.json");
    let linked = path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink());
    let parsed = (!linked)
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(|v| v.is_object() && nesting(v) <= MAX_DEPTH);
    let Some(Value::Object(map)) = parsed else {
        return State::default();
    };
    let files = match map.get("files") {
        Some(Value::Object(files)) => files
            .iter()
            .filter(|(_, v)| v.is_object())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Map::new(),
    };
    let written = match map.get("written") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    State { files, written }
}

fn save_state(inbox: &Path, state: &State) -> Result<(), Die> {
    let doc = json!({"files": state.files, "written": state.written});
    fsutil::atomic_write(&inbox.join(".mine-state.json"), &dump(&doc)).map_err(|e| io_die(&e))
}

/// Name to pinned version of the skills, rules and agents `grimoire.lock` lists.
pub(super) fn load_lock(toplevel: &Path) -> BTreeMap<String, String> {
    let table = std::fs::read_to_string(toplevel.join("grimoire.lock"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .unwrap_or_default();
    let mut out = BTreeMap::new();
    for kind in ["skill", "rule", "agent"] {
        let Some(toml::Value::Array(rows)) = table.get(kind) else {
            continue;
        };
        for row in rows.iter().filter_map(toml::Value::as_table) {
            let pin = ["pinned", "hash"]
                .iter()
                .filter_map(|k| row.get(*k).and_then(toml::Value::as_str))
                .find(|v| !v.is_empty());
            if let (Some(name), Some(pin)) = (row.get("name").and_then(toml::Value::as_str), pin) {
                out.insert(name.to_owned(), pin.to_owned());
            }
        }
    }
    out
}

/// The entry's own version, else the lock's pin, else `unknown`; `None` for a project entry.
pub(super) fn stamp_version(entry: &Value, lock: &BTreeMap<String, String>) -> Option<String> {
    let artifact = entry.get("artifact").and_then(Value::as_str);
    if artifact == Some("project") {
        return None;
    }
    let own = entry
        .get("version")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty());
    Some(own.map_or_else(
        || {
            artifact
                .and_then(|a| lock.get(a))
                .map_or_else(|| "unknown".to_owned(), Clone::clone)
        },
        str::to_owned,
    ))
}

fn iso(micros: i64) -> String {
    jiff::Timestamp::from_microsecond(micros).map_or_default(crate::py::utc_stamp_of)
}

fn compact(micros: i64) -> String {
    jiff::Timestamp::from_microsecond(micros)
        .map_or_default(|t| t.strftime("%Y%m%dT%H%M%SZ").to_string())
}

/// A cost in minutes: an `int` when it is whole.
fn minutes(ms: i64) -> Value {
    let cost = round(float(ms) / 60000.0, 1);
    if cost.fract().abs() < 1e-9 {
        Value::from(trunc(cost))
    } else {
        json!(cost)
    }
}

fn shown(cost: &Value) -> String {
    match cost.as_f64().filter(|_| cost.is_f64()) {
        Some(x) => crate::py::repr_float(x),
        None => cost.to_string(),
    }
}

/// `(counter, entry)` for each threshold the delta crosses.
fn crossed(
    key: &str,
    new: Total,
    old: (i64, i64),
    th: &Thresholds,
    session: &str,
) -> Vec<(&'static str, Map<String, Value>)> {
    let (artifact, call) = key.split_once('|').unwrap_or((key, ""));
    let (d_ms, d_err) = (new.ms - old.0, new.errors - old.1);
    let cost = minutes(d_ms);
    let base = |kind: &str, cost_min: Value, what: String, tell: &str| -> Map<String, Value> {
        let entry = json!({
            "v": 1, "ts": iso(new.ts), "scope": "unknown", "artifact": artifact,
            "source": "trajectory", "evidence": format!("session {session}"),
            "kind": kind, "cost_min": cost_min, "what": what, "tell": tell,
        });
        entry.as_object().cloned().unwrap_or_default()
    };
    let mut out = Vec::new();
    if float(d_ms) >= th.mine_slow_min * 60000.0 {
        let what = format!("`{call}` spent {} min of tool-busy time", shown(&cost));
        let tell = "paired tool_use/tool_result timing in the transcript";
        out.push(("ms", base("slow", cost, what, tell)));
    }
    if float(d_err) >= th.mine_errors {
        let what = format!(
            "`{call}` failed {d_err} times ({} immediate same-key retries)",
            new.retries
        );
        let tell = "tool_result is_error in the transcript";
        out.push(("errors", base("pitfall", json!(0), what, tell)));
    }
    out
}

/// What one transcript's settling needs besides its totals.
struct Settling<'a> {
    paths: &'a Paths,
    lock: &'a BTreeMap<String, String>,
    th: &'a Thresholds,
    file: &'a Path,
    session: &'a str,
}

fn stored_int(prior: Option<&Value>, key: &str) -> i64 {
    prior
        .and_then(|p| p.get(key))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

/// Publishes each crossed delta of one transcript and advances its stored totals; the new entries.
fn settle(
    ctx: &Settling<'_>,
    state: &mut State,
    scanned: &Scan,
    stored: &Map<String, Value>,
) -> Result<usize, Die> {
    let mut written = 0;
    let mut keep = Map::new();
    let keys: BTreeSet<&String> = scanned.totals.keys().chain(stored.keys()).collect();
    for key in keys {
        let fresh_total = Total {
            ms: 0,
            errors: 0,
            ts: 0,
            retries: 0,
        };
        let new = scanned.totals.get(key).copied().unwrap_or(fresh_total);
        let prior = stored.get(key).filter(|v| v.is_object());
        let mut old = (stored_int(prior, "ms"), stored_int(prior, "errors"));
        if new.ms < old.0 || new.errors < old.1 {
            old = (new.ms, new.errors);
        } else {
            for (field, mut entry) in crossed(key, new, old, ctx.th, ctx.session) {
                let entry = &mut entry;
                if let Some(version) = stamp_version(&Value::Object(entry.clone()), ctx.lock) {
                    entry.insert("version".to_owned(), json!(version));
                }
                let counter = if field == "ms" { new.ms } else { new.errors };
                let kind = entry
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let name = entry_name(ctx.file, key, kind, counter, new.ts);
                let data = dump(&Value::Object(entry.clone()));
                let published = publish(&ctx.paths.inbox, &name, &data).map_err(|e| io_die(&e))?;
                if published || is_same_file(&ctx.paths.inbox.join(&name), &data) {
                    written += usize::from(published);
                    if field == "ms" {
                        old.0 = new.ms;
                    } else {
                        old.1 = new.errors;
                    }
                    if !state.written.contains(&name) {
                        state.written.push(name);
                    }
                }
            }
        }
        if old.0 != 0 || old.1 != 0 {
            keep.insert(key.clone(), json!({"ms": old.0, "errors": old.1}));
        }
    }
    state
        .files
        .insert(ctx.file.display().to_string(), json!({"totals": keep}));
    Ok(written)
}

/// `<UTC stamp>-<sha8 of file|key|kind|counter>.json`: the same crossing always names the same file.
fn entry_name(file: &Path, key: &str, kind: &str, counter: i64, ts: i64) -> String {
    let digest = sha8(&format!("{}|{key}|{kind}|{counter}", file.display()));
    format!("{}-{digest}.json", compact(ts))
}

/// A crash-replayed identical file is ours; anything else keeps the delta pending.
fn is_same_file(path: &Path, data: &[u8]) -> bool {
    let linked = path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink());
    !linked && path.is_file() && std::fs::read(path).is_ok_and(|b| b == data)
}

/// The path as Python's `Path(text)` prints it: no `.` components, no trailing slash.
fn normal(text: &str) -> PathBuf {
    let path: PathBuf = Path::new(text)
        .components()
        .filter(|c| *c != Component::CurDir)
        .collect();
    if path.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        path
    }
}

fn mangled(root: &str) -> String {
    root.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(200)
        .collect()
}

fn names_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .collect();
    out.sort();
    out
}

/// A directory's transcripts, then its sub-agents' (`<session>/subagents/agent-*.jsonl`).
fn transcripts_of(dir: &Path) -> Vec<PathBuf> {
    let top = names_in(dir)
        .into_iter()
        .filter(|(name, path)| name.strip_suffix(".jsonl").is_some() && path.is_file())
        .map(|(_, path)| path);
    let mut subs: Vec<PathBuf> = names_in(dir)
        .into_iter()
        .filter(|(_, path)| path.is_dir())
        .flat_map(|(_, path)| names_in(&path.join("subagents")))
        .filter(|(name, path)| {
            name.starts_with("agent-") && name.strip_suffix(".jsonl").is_some() && path.is_file()
        })
        .map(|(_, path)| path)
        .collect();
    subs.sort();
    top.chain(subs).collect()
}

/// The directories of `root` named after one of the worktrees.
fn project_dirs(root: &Path, roots: &[String]) -> Vec<PathBuf> {
    let prefixes: Vec<String> = roots.iter().map(|r| mangled(r)).collect();
    names_in(root)
        .into_iter()
        .filter(|(name, path)| path.is_dir() && prefixes.iter().any(|p| name.starts_with(p)))
        .map(|(_, path)| path)
        .collect()
}

fn mtime_ns(path: &Path) -> Option<i64> {
    let since = std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    i64::try_from(since.as_nanos()).ok()
}

/// What a run adds up.
#[derive(Default)]
struct Totals {
    written: usize,
    bad_files: usize,
    scanned: usize,
    pairs: u32,
    versions: BTreeSet<String>,
    stamps: Vec<i64>,
}

impl Totals {
    fn add(&mut self, scanned: &Scan) {
        self.scanned += 1;
        self.pairs += scanned.pairs;
        if scanned.counted > 0 {
            self.bad_files += 1;
            self.versions.extend(scanned.versions.iter().cloned());
        }
        self.stamps.extend(scanned.ts.iter().copied());
    }
}

fn degraded(sum: &Totals) -> Vec<String> {
    let mut out = Vec::new();
    if sum.bad_files > 0 {
        let seen: Vec<&str> = sum.versions.iter().map(String::as_str).collect();
        let versions = if seen.is_empty() {
            "none".to_owned()
        } else {
            seen.join(", ")
        };
        out.push(format!(
            "transcript shape: {} file(s) with unrecognised records (record versions: {versions})",
            sum.bad_files
        ));
    }
    if sum.scanned > 0 && sum.pairs == 0 {
        out.push(format!(
            "transcript shape: no tool call paired in {} scanned file(s)",
            sum.scanned
        ));
    }
    out
}

/// Python's `round(minutes, 1)` of the stamps' span; the integer 0 when there are none.
fn span_min(stamps: &[i64]) -> Value {
    let (Some(first), Some(last)) = (stamps.iter().min(), stamps.iter().max()) else {
        return json!(0);
    };
    let seconds = float(last - first) / 1e6;
    json!(round(seconds / 60.0, 1))
}

/// Replays a sub-agent under the skill in force in its parent when it began.
fn sub_agent_scan(
    records: &[Option<Value>],
    file: &Path,
    session: &str,
    roots: &[String],
    cache: &mut BTreeMap<PathBuf, Scan>,
) -> Scan {
    let first = records
        .iter()
        .flatten()
        .find_map(|r| r.get("timestamp").and_then(instant));
    let parent = file
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(|d| d.join(format!("{session}.jsonl")));
    let mut skill = "project".to_owned();
    if let (Some(parent), Some(first)) = (parent, first)
        && parent.is_file()
    {
        let session_scan = cached(cache, &parent, roots);
        if let Some((_, name)) = session_scan.skills.iter().rev().find(|(t, _)| *t < first) {
            skill.clone_from(name);
        }
    }
    scan(records, roots, &skill)
}

fn cached<'a>(cache: &'a mut BTreeMap<PathBuf, Scan>, path: &Path, roots: &[String]) -> &'a Scan {
    cache.entry(path.to_path_buf()).or_insert_with(|| {
        let records = read_records(path).unwrap_or_default();
        scan(&records, roots, "project")
    })
}

/// `mine`: settles every changed transcript of the repository's projects.
pub(super) fn mine(cwd: &Path, transcripts: Option<&str>, th: &Thresholds) -> Result<String, Die> {
    let paths = paths::resolve(cwd)?;
    let root = transcripts.filter(|t| !t.is_empty()).map_or_else(
        || {
            let config = std::env::var("CLAUDE_CONFIG_DIR")
                .ok()
                .filter(|c| !c.is_empty())
                .map_or_else(
                    || {
                        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
                        PathBuf::from(home).join(".claude")
                    },
                    |c| normal(&c),
                );
            config.join("projects")
        },
        normal,
    );
    let roots: Vec<String> = paths
        .trees
        .iter()
        .map(|t| t.to_string_lossy().into_owned())
        .collect();
    let dirs = if root.is_dir() {
        project_dirs(&root, &roots)
    } else {
        Vec::new()
    };
    if dirs.is_empty() {
        return Ok(emit(&json!({
            "written": 0, "span_min": 0,
            "degraded": [format!("no Claude Code transcripts for {}", paths.main.display())],
        })));
    }
    store::ensure_inbox(&paths)?;
    let lock = load_lock(&paths.toplevel);
    let mut run = Run {
        state: load_state(&paths.inbox),
        cache: BTreeMap::new(),
        sum: Totals::default(),
        paths: &paths,
        lock: &lock,
        th,
        roots: &roots,
    };
    for file in dirs.iter().flat_map(|d| transcripts_of(d)) {
        run.file(&file)?;
    }
    let sum = run.sum;
    Ok(emit(&json!({
        "written": sum.written,
        "span_min": span_min(&sum.stamps),
        "degraded": degraded(&sum),
    })))
}

/// One `mine` run: what it remembers and what it has added up so far.
struct Run<'a> {
    state: State,
    cache: BTreeMap<PathBuf, Scan>,
    sum: Totals,
    paths: &'a Paths,
    lock: &'a BTreeMap<String, String>,
    th: &'a Thresholds,
    roots: &'a [String],
}

impl Run<'_> {
    fn file(&mut self, file: &Path) -> Result<(), Die> {
        let Some(mtime) = mtime_ns(file) else {
            return Ok(());
        };
        let key = file.display().to_string();
        let prev = self.state.files.get(&key).cloned().unwrap_or_default();
        if prev.get("mtime").and_then(Value::as_i64) == Some(mtime) {
            return Ok(());
        }
        let sub = file
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == "subagents");
        let session = session_id(file, sub);
        let scanned = if sub {
            let records = read_records(file).unwrap_or_default();
            sub_agent_scan(&records, file, &session, self.roots, &mut self.cache)
        } else {
            cached(&mut self.cache, file, self.roots).clone()
        };
        self.sum.add(&scanned);
        let stored = prev
            .get("totals")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let ctx = Settling {
            paths: self.paths,
            lock: self.lock,
            th: self.th,
            file,
            session: &session,
        };
        self.sum.written += settle(&ctx, &mut self.state, &scanned, &stored)?;
        if let Some(Value::Object(entry)) = self.state.files.get_mut(&key) {
            entry.insert("mtime".to_owned(), json!(mtime));
        }
        // Persisted per file: a crash on a later file never re-emits this one's deltas.
        save_state(&self.paths.inbox, &self.state)
    }
}

fn session_id(file: &Path, sub: bool) -> String {
    let name = if sub {
        file.parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
    } else {
        file.file_stem()
    };
    let name = name.map_or_default(|n| n.to_string_lossy().into_owned());
    if SESSION.is_match(&name) {
        name
    } else {
        "unknown".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_cost_is_an_integer_and_a_part_a_decimal() {
        assert_eq!(minutes(720_000), json!(12));
        assert_eq!(minutes(750_000), json!(12.5));
        assert_eq!(shown(&minutes(750_000)), "12.5");
        assert_eq!(shown(&minutes(720_000)), "12");
    }

    #[test]
    fn an_entry_name_is_the_stamp_and_the_digest_of_file_key_kind_and_counter() {
        // Digests computed with retro.py: sha256(f"{f}|{akey}|{kind}|{counter}")[:8].
        let file = Path::new("/home/x/session.jsonl");
        let ts = 1_767_261_600_000_000;
        assert_eq!(
            entry_name(file, "project|Bash", "slow", 1_800_000, ts),
            "20260101T100000Z-7567e768.json"
        );
        assert_eq!(
            entry_name(file, "hex-plan|Bash git", "pitfall", 3, ts),
            "20260101T100000Z-3217e184.json"
        );
    }

    #[test]
    fn paths_lose_dot_components_and_trailing_slashes() {
        assert_eq!(normal("a/./b/"), PathBuf::from("a/b"));
        assert_eq!(normal("."), PathBuf::from("."));
    }

    #[test]
    fn project_dirs_replace_every_non_alphanumeric_character() {
        assert_eq!(mangled("/a b/c_d"), "-a-b-c-d");
        assert_eq!(mangled(&"x".repeat(300)).len(), 200);
    }

    #[test]
    fn the_span_is_a_decimal_or_the_integer_zero() {
        assert_eq!(span_min(&[]), json!(0));
        assert_eq!(span_min(&[0, 90_000_000]), json!(1.5));
        assert_eq!(span_min(&[5, 5]), json!(0.0));
    }

    #[test]
    fn a_version_comes_from_the_entry_then_the_lock_then_unknown() {
        let lock = BTreeMap::from([("hex-plan".to_owned(), "pin1".to_owned())]);
        let pin = |a: &str, v: Option<&str>| {
            let mut e = json!({"artifact": a});
            if let Some(v) = v {
                e["version"] = json!(v);
            }
            stamp_version(&e, &lock)
        };
        assert_eq!(pin("hex-plan", None).as_deref(), Some("pin1"));
        assert_eq!(pin("hex-plan", Some("9")).as_deref(), Some("9"));
        assert_eq!(pin("other", None).as_deref(), Some("unknown"));
        assert_eq!(pin("project", None), None);
    }
}
