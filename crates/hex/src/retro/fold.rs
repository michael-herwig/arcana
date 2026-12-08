//! `fold`: a decisions file applied to the ledger; the whole file is checked before anything is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jiff::civil::Date;
use serde_json::{Map, Value, json};

use super::Die;
use super::entry::{KINDS, SEVERITIES, instant, name_ok};
use super::inputs::load_json;
use super::ledger::{Row, day_ok, id_ok, load_rows, owner_ok};
use super::mine::{load_lock, load_state, stamp_version};
use super::num::{Num, float, trunc};
use super::paths::{self, Paths};
use super::store::{self, dump, emit, io_die, parse_entry, tracked_in, tracked_paths};
use super::thresholds::Thresholds;
use crate::fsutil;
use crate::py::{py_strip, repr, utc_stamp_of};

type Item<'a> = &'a Map<String, Value>;

/// The fold's moment: its stamp and its UTC date.
struct Clock {
    at: String,
    today: Date,
}

impl Clock {
    fn now() -> Self {
        let now = jiff::Timestamp::now();
        Self {
            at: utc_stamp_of(now),
            today: jiff::tz::TimeZone::UTC.to_datetime(now).date(),
        }
    }

    fn today(&self) -> String {
        self.today.to_string()
    }

    /// The date `days` after today, truncated like Python's `int()`.
    fn after(&self, days: f64) -> String {
        self.today
            .checked_add(jiff::Span::new().days(trunc(days)))
            .unwrap_or(self.today)
            .to_string()
    }
}

fn text<'a>(item: Item<'a>, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The list `key` of the decisions: objects whose `fields` are all strings.
fn items<'a>(dec: Item<'a>, key: &str, fields: &[&str]) -> Result<Vec<Item<'a>>, Die> {
    let bad = || {
        Die::invalid(format!(
            "decisions `{key}` must be a list of objects with string {}",
            fields.join(", ")
        ))
    };
    let list = match dec.get(key) {
        None => return Ok(Vec::new()),
        Some(Value::Array(list)) => list,
        Some(_) => return Err(bad()),
    };
    list.iter()
        .map(|i| {
            i.as_object()
                .filter(|m| {
                    fields
                        .iter()
                        .all(|f| m.get(*f).is_some_and(Value::is_string))
                })
                .ok_or_else(bad)
        })
        .collect()
}

/// The five lists of a decisions file.
struct Plan<'a> {
    creates: Vec<Item<'a>>,
    sets: Vec<Item<'a>>,
    assigns: Vec<Item<'a>>,
    ignores: Vec<Item<'a>>,
    statuses: Vec<Item<'a>>,
}

impl<'a> Plan<'a> {
    fn parse(dec: Item<'a>) -> Result<Self, Die> {
        Ok(Self {
            creates: items(
                dec,
                "create",
                &["id", "title", "scope", "artifact", "kind", "owner"],
            )?,
            sets: items(dec, "set", &["id"])?,
            assigns: items(dec, "assign", &["file", "id"])?,
            ignores: items(dec, "ignore", &["file", "reason"])?,
            statuses: items(dec, "status", &["id", "to"])?,
        })
    }

    fn touched(&self) -> BTreeSet<&str> {
        [&self.creates, &self.assigns, &self.statuses, &self.sets]
            .into_iter()
            .flatten()
            .map(|x| text(x, "id"))
            .collect()
    }
}

fn create_rows(
    creates: &[Item<'_>],
    rows: &mut BTreeMap<String, Row>,
    th: &Thresholds,
    clock: &Clock,
) -> Result<(), Die> {
    for c in creates {
        let id = text(c, "id");
        let bad = |why: &str| Die::invalid(format!("create {}: {why}", repr(id)));
        if !id_ok(id) || rows.contains_key(id) {
            return Err(bad("invalid or existing id"));
        }
        let title = text(c, "title").chars().count();
        let valid = (1..=120).contains(&title)
            && ["harness", "project", "unknown"].contains(&text(c, "scope"))
            && name_ok(text(c, "artifact"))
            && KINDS.contains(&text(c, "kind"));
        if !valid {
            return Err(bad("invalid title, scope, artifact or kind"));
        }
        if !c.get("owner").is_some_and(owner_ok) {
            return Err(bad("owner must be 1 to 80 characters"));
        }
        if ["due", "expires"]
            .iter()
            .any(|k| c.get(*k).is_some_and(|v| !day_ok(v)))
        {
            return Err(bad("due and expires must be YYYY-MM-DD dates"));
        }
        let date = |key: &str, days: f64| {
            Some(text(c, key))
                .filter(|d| !d.is_empty())
                .map_or_else(|| clock.after(days), str::to_owned)
        };
        let due = date("due", th.due_days);
        let expires = date("expires", th.expiry_days);
        if due > expires {
            return Err(bad(&format!("due {due} is after expires {expires}")));
        }
        rows.insert(id.to_owned(), new_row(c, &due, &expires));
    }
    Ok(())
}

fn new_row(c: Item<'_>, due: &str, expires: &str) -> Row {
    let row = json!({
        "v": 1, "id": text(c, "id"), "title": text(c, "title"), "scope": text(c, "scope"),
        "artifact": text(c, "artifact"), "kind": text(c, "kind"), "severity": null,
        "status": "open", "entries": [], "occurrences": 0, "folds": 0,
        "first_seen": null, "last_seen": null, "folded_at": null, "cost_min": 0,
        "versions": [], "fixed": null, "owner": text(c, "owner"), "due": due, "expires": expires,
    });
    row.as_object().cloned().unwrap_or_default()
}

/// `set` items, each checked against the row it would build.
fn check_sets(sets: &[Item<'_>], rows: &BTreeMap<String, Row>) -> Result<(), Die> {
    type Span = (Option<String>, Option<String>);
    let mut sim: BTreeMap<&str, Span> = BTreeMap::new();
    for st in sets {
        let id = text(st, "id");
        let Some(row) = rows.get(id) else {
            return Err(Die::invalid(format!("set: unknown id {}", repr(id))));
        };
        let present = |k: &str| st.contains_key(k);
        if !["owner", "due", "expires"].iter().any(|k| present(k)) {
            return Err(Die::invalid(format!(
                "set {id}: needs owner, due or expires"
            )));
        }
        let owner_bad = st.get("owner").is_some_and(|v| !owner_ok(v));
        let day_bad = ["due", "expires"]
            .iter()
            .any(|k| st.get(*k).is_some_and(|v| !day_ok(v)));
        if owner_bad || day_bad {
            return Err(Die::invalid(format!(
                "set {id}: invalid owner (1 to 80 chars) or date (YYYY-MM-DD)"
            )));
        }
        let held = |k: &str| row.get(k).and_then(Value::as_str).map(str::to_owned);
        let cur = sim
            .entry(id)
            .or_insert_with(|| (held("due"), held("expires")));
        if let Some(due) = st.get("due").and_then(Value::as_str) {
            cur.0 = Some(due.to_owned());
        }
        if let Some(expires) = st.get("expires").and_then(Value::as_str) {
            cur.1 = Some(expires.to_owned());
        }
        if let (Some(due), Some(expires)) = (&cur.0, &cur.1)
            && !due.is_empty()
            && !expires.is_empty()
            && due > expires
        {
            return Err(Die::invalid(format!(
                "set {id}: due {due} is after expires {expires}"
            )));
        }
    }
    Ok(())
}

/// The files the decisions name: all of them once, and the consumed entries an assignment reads.
struct Files {
    seen: BTreeSet<String>,
    from_consumed: BTreeMap<String, Value>,
}

fn check_files(
    plan: &Plan<'_>,
    rows: &BTreeMap<String, Row>,
    entries: &BTreeMap<String, Value>,
    paths: &Paths,
) -> Result<Files, Die> {
    let recorded: BTreeSet<&str> = rows
        .values()
        .filter_map(|r| r.get("entries").and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let consumed = paths.inbox.join("consumed");
    let mut files = Files {
        seen: BTreeSet::new(),
        from_consumed: BTreeMap::new(),
    };
    let named = plan
        .assigns
        .iter()
        .map(|a| (*a, Some(text(a, "id"))))
        .chain(plan.ignores.iter().map(|i| (*i, None)));
    for (item, rid) in named {
        let f = text(item, "file");
        if f.is_empty() || f.contains(['/', '\\']) || f.contains("..") || f.starts_with('.') {
            return Err(Die::invalid(format!(
                "file {} is not a bare entry basename",
                repr(f)
            )));
        }
        if !files.seen.insert(f.to_owned()) {
            return Err(Die::invalid(format!("file {f} is referenced twice")));
        }
        let cpath = consumed.join(f);
        let linked = cpath
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        let in_consumed = cpath.is_file() && !linked;
        if !entries.contains_key(f) && !in_consumed {
            return Err(Die::invalid(format!(
                "file {f} is neither a valid inbox entry nor in inbox/consumed/"
            )));
        }
        let Some(rid) = rid else {
            continue;
        };
        if !rows.contains_key(rid) {
            return Err(Die::invalid(format!(
                "assign {f}: unknown id {}",
                repr(rid)
            )));
        }
        if !entries.contains_key(f) && !recorded.contains(f) {
            let data = std::fs::read(&cpath).map_err(|e| io_die(&e))?;
            let entry = parse_entry(&data)
                .map_err(|reason| Die::invalid(format!("consumed entry {f}: {reason}")))?;
            files.from_consumed.insert(f.to_owned(), entry);
        }
    }
    Ok(files)
}

fn check_statuses(statuses: &[Item<'_>], rows: &BTreeMap<String, Row>) -> Result<(), Die> {
    for s in statuses {
        let (id, to) = (text(s, "id"), text(s, "to"));
        let refuse = |why: &str| Die::invalid(format!("status {id}: {why}"));
        if !rows.contains_key(id) {
            return Err(Die::invalid(format!("status: unknown id {}", repr(id))));
        }
        if !["open", "deferred", "fixed"].contains(&to) {
            return Err(refuse("`to` must be open, deferred or fixed"));
        }
        if to == "fixed" && py_strip(text(s, "by")).is_empty() {
            return Err(refuse("fixed needs `by`"));
        }
        let flag = |key: &str| match s.get(key) {
            None => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(refuse(&format!("`{key}` must be true or false"))),
        };
        if flag("shipped")? && to != "fixed" {
            return Err(refuse("`shipped` only with `to: fixed`"));
        }
        if flag("declined")? && to != "deferred" {
            return Err(refuse("`declined` only with `to: deferred`"));
        }
    }
    Ok(())
}

/// What the apply step reads besides the rows.
struct Apply<'a> {
    th: &'a Thresholds,
    clock: &'a Clock,
    lock: &'a BTreeMap<String, String>,
    trusted: BTreeSet<String>,
    entries: &'a BTreeMap<String, Value>,
    files: &'a Files,
}

fn strings_of(row: &Row, key: &str) -> BTreeSet<String> {
    row.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

fn set_strings(row: &mut Row, key: &str, values: BTreeSet<String>) {
    row.insert(
        key.to_owned(),
        json!(values.into_iter().collect::<Vec<_>>()),
    );
}

/// Adds one entry to a row: counts, severity, dates, versions, cost and reopening.
fn absorb(row: &mut Row, file: &str, e: &Value, ctx: &Apply<'_>) {
    let mut names = strings_of(row, "entries");
    names.insert(file.to_owned());
    row.insert("occurrences".to_owned(), json!(names.len()));
    set_strings(row, "entries", names);
    let rank = |s: &str| SEVERITIES.iter().position(|x| *x == s);
    if let Some(sev) = e
        .get("severity")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        let current = row.get("severity").and_then(Value::as_str).and_then(rank);
        if current.is_none_or(|c| rank(sev) > Some(c)) {
            row.insert("severity".to_owned(), json!(sev));
        }
    }
    let ts = e.get("ts").and_then(instant).unwrap_or_default();
    let moved = |key: &str, test: fn(i64, i64) -> bool| {
        row.get(key)
            .and_then(instant)
            .is_none_or(|seen| test(ts, seen))
    };
    let (new_first, new_last) = (
        moved("first_seen", |new, seen| new < seen),
        moved("last_seen", |new, seen| new > seen),
    );
    if new_first {
        row.insert("first_seen".to_owned(), e["ts"].clone());
    }
    if new_last {
        row.insert("last_seen".to_owned(), e["ts"].clone());
    }
    // An occurrence after a decline is new evidence.
    if row
        .get("declined_at")
        .and_then(instant)
        .is_some_and(|declined| ts > declined)
    {
        row.remove("declined_at");
    }
    let version = stamp_version(e, ctx.lock);
    if let Some(version) = &version {
        let mut versions = strings_of(row, "versions");
        versions.insert(version.clone());
        set_strings(row, "versions", versions);
    }
    if ctx.trusted.contains(file) && e.get("source").and_then(Value::as_str) == Some("trajectory") {
        let held = row.get("cost_min").and_then(Num::of).unwrap_or(Num::Int(0));
        let added = e.get("cost_min").and_then(Num::of).unwrap_or(Num::Int(0));
        row.insert("cost_min".to_owned(), held.plus(added).rounded(2).value());
    }
    reopen(row, ts, version.as_deref());
}

/// A fixed row with an occurrence after its fix, from a version that is not stale, reopens.
fn reopen(row: &mut Row, ts: i64, version: Option<&str>) {
    if row.get("status").and_then(Value::as_str) != Some("fixed") {
        return;
    }
    let Some(fixed) = row.get("fixed").and_then(Value::as_object) else {
        return;
    };
    let after_fix = fixed.get("at").and_then(instant).is_some_and(|at| ts > at);
    let stale = fixed
        .get("stale_versions")
        .and_then(Value::as_array)
        .is_some_and(|list| version.is_some_and(|v| list.iter().any(|s| s.as_str() == Some(v))));
    if after_fix && !stale {
        row.insert("status".to_owned(), json!("reopened"));
    }
}

/// New evidence on an expired row reopens it and restarts its clock.
fn revive(row: &mut Row, ctx: &Apply<'_>) {
    if row.get("status").and_then(Value::as_str) == Some("expired") {
        row.insert("status".to_owned(), json!("open"));
        row.remove("expired_at");
        row.insert("due".to_owned(), json!(ctx.clock.after(ctx.th.due_days)));
        row.insert(
            "expires".to_owned(),
            json!(ctx.clock.after(ctx.th.expiry_days)),
        );
    }
}

/// Applies the assignments; returns the ids that gained an entry.
fn assign_all(
    assigns: &[Item<'_>],
    rows: &mut BTreeMap<String, Row>,
    ctx: &Apply<'_>,
) -> BTreeSet<String> {
    let mut recorded: BTreeSet<String> = rows
        .values()
        .flat_map(|r| strings_of(r, "entries"))
        .collect();
    let mut gained = BTreeSet::new();
    for a in assigns {
        let (file, id) = (text(a, "file"), text(a, "id"));
        // Never assigned twice: a crash re-run cannot double count.
        if !recorded.insert(file.to_owned()) {
            continue;
        }
        let entry = ctx
            .entries
            .get(file)
            .or_else(|| ctx.files.from_consumed.get(file));
        let (Some(row), Some(entry)) = (rows.get_mut(id), entry) else {
            continue;
        };
        gained.insert(id.to_owned());
        revive(row, ctx);
        absorb(row, file, entry, ctx);
    }
    for id in &gained {
        if let Some(row) = rows.get_mut(id) {
            let folds = row.get("folds").and_then(Value::as_i64).unwrap_or(0);
            row.insert("folds".to_owned(), json!(folds + 1));
        }
    }
    gained
}

fn apply_statuses(statuses: &[Item<'_>], rows: &mut BTreeMap<String, Row>, clock: &Clock) {
    for s in statuses {
        let Some(row) = rows.get_mut(text(s, "id")) else {
            continue;
        };
        let to = text(s, "to");
        row.insert("status".to_owned(), json!(to));
        row.remove("expired_at");
        let flag = |k: &str| s.get(k) == Some(&Value::Bool(true));
        if flag("declined") {
            row.insert("declined_at".to_owned(), json!(clock.at));
        } else if to != "deferred" {
            row.remove("declined_at");
        }
        if to == "fixed" {
            // `shipped`: the fix is already in the stamped versions, so none is stale.
            let mut stale = strings_of(row, "versions");
            stale.remove("unknown");
            let stale: Vec<String> = if flag("shipped") {
                Vec::new()
            } else {
                stale.into_iter().collect()
            };
            row.insert(
                "fixed".to_owned(),
                json!({"at": clock.at, "by": text(s, "by"), "stale_versions": stale}),
            );
        }
    }
}

fn apply_sets(sets: &[Item<'_>], rows: &mut BTreeMap<String, Row>) {
    for st in sets {
        let Some(row) = rows.get_mut(text(st, "id")) else {
            continue;
        };
        for key in ["owner", "due", "expires"] {
            if let Some(value) = st.get(key) {
                row.insert(key.to_owned(), value.clone());
            }
        }
    }
}

fn is_live(row: &Row) -> bool {
    matches!(
        row.get("status").and_then(Value::as_str),
        Some("open" | "deferred" | "reopened")
    )
}

/// Ids of live, untouched rows whose `expires` is before today, now marked expired.
fn expire(
    rows: &mut BTreeMap<String, Row>,
    touched: &BTreeSet<&str>,
    clock: &Clock,
) -> Vec<String> {
    let today = clock.today();
    let ids: Vec<String> = rows
        .iter()
        .filter(|(id, r)| {
            !touched.contains(id.as_str())
                && is_live(r)
                && r.get("expires")
                    .and_then(Value::as_str)
                    .is_some_and(|e| !e.is_empty() && e < today.as_str())
        })
        .map(|(id, _)| id.clone())
        .collect();
    for id in &ids {
        if let Some(row) = rows.get_mut(id) {
            row.insert("status".to_owned(), json!("expired"));
            row.insert("expired_at".to_owned(), json!(clock.at));
        }
    }
    ids
}

fn bytes(row: &Row) -> Vec<u8> {
    dump(&Value::Object(row.clone()))
}

/// Moves the named inbox files into `consumed/` and the malformed ones into `rejected/`.
fn move_files(
    paths: &Paths,
    seen: &BTreeSet<String>,
    malformed: &[String],
) -> Result<(usize, usize), Die> {
    let present = |f: &String| paths.inbox.join(f).symlink_metadata().is_ok();
    let consumed: Vec<&String> = seen.iter().filter(|f| present(f)).collect();
    let rejected: Vec<&String> = malformed.iter().filter(|f| !seen.contains(*f)).collect();
    for (dest, names) in [("consumed", &consumed), ("rejected", &rejected)] {
        for f in names {
            let dir = paths.inbox.join(dest);
            if let Err(e) = std::fs::create_dir(&dir)
                && e.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(io_die(&e));
            }
            std::fs::rename(paths.inbox.join(f), dir.join(f)).map_err(|e| io_die(&e))?;
        }
    }
    Ok((consumed.len(), rejected.len()))
}

/// How `fold` judges a row for its report.
struct Report<'a> {
    th: &'a Thresholds,
    wall: Option<f64>,
    today: String,
}

impl Report<'_> {
    fn big(&self, row: &Row) -> bool {
        let cost = row
            .get("cost_min")
            .and_then(Num::of)
            .map_or(0.0, Num::as_f64);
        let count = |k: &str| row.get(k).and_then(Value::as_i64).map_or(0.0, float);
        self.wall
            .is_some_and(|w| w > 0.0 && cost >= self.th.bar_cost_fraction * w)
            || (count("occurrences") >= self.th.bar_occurrences
                && count("folds") >= self.th.bar_folds)
    }

    fn overdue(&self, row: &Row) -> bool {
        is_live(row)
            && row
                .get("due")
                .and_then(Value::as_str)
                .is_some_and(|d| !d.is_empty() && d < self.today.as_str())
    }

    fn item(&self, id: &str, row: &Row, expired: &[String]) -> Value {
        let held = |k: &str| row.get(k).cloned().unwrap_or(Value::Null);
        json!({
            "id": id, "status": held("status"), "occurrences": held("occurrences"),
            "folds": held("folds"), "cost_min": held("cost_min"), "big": self.big(row),
            "reopened": row.get("status").and_then(Value::as_str) == Some("reopened"),
            "declined": row.contains_key("declined_at"),
            "owner": held("owner"), "due": held("due"), "expires": held("expires"),
            "overdue": self.overdue(row), "expired": expired.iter().any(|e| e == id),
        })
    }
}

/// `fold`: validates the decisions file whole, then writes the rows and moves the files.
///
/// # Errors
/// Exit 2 for an unusable decisions file or ledger row, exit 3 for an environment failure.
pub(super) fn fold(
    cwd: &Path,
    file: &str,
    wall: Option<f64>,
    th: &Thresholds,
) -> Result<String, Die> {
    let paths = paths::resolve(cwd)?;
    let dec = load_json(file)?;
    let header = dec.as_object().filter(|m| match m.get("v") {
        None => true,
        Some(v) => v.is_i64() && v.as_i64() == Some(1),
    });
    let Some(dec) = header else {
        return Err(Die::invalid(
            "decisions must be an object with v 1".to_owned(),
        ));
    };
    let mut rows = load_rows(&paths)?;
    let before: BTreeMap<String, Vec<u8>> =
        rows.iter().map(|(id, r)| (id.clone(), bytes(r))).collect();
    let found = store::read_inbox(&paths)?;
    let entries: BTreeMap<String, Value> = found.entries.into_iter().collect();
    let clock = Clock::now();
    let plan = Plan::parse(dec)?;
    create_rows(&plan.creates, &mut rows, th, &clock)?;
    check_sets(&plan.sets, &rows)?;
    let files = check_files(&plan, &rows, &entries, &paths)?;
    check_statuses(&plan.statuses, &rows)?;

    // Validated: apply in memory, write the rows, then move the files.
    let planted = tracked_paths(&paths);
    let consumed_dir = paths.inbox.join("consumed");
    let mut trusted = if planted.contains(&paths.inbox.join(".mine-state.json")) {
        BTreeSet::new()
    } else {
        load_state(&paths.inbox).written.into_iter().collect()
    };
    for planted_name in tracked_in(&planted, &consumed_dir) {
        trusted.remove(&planted_name);
    }
    let lock = load_lock(&paths.toplevel);
    let ctx = Apply {
        th,
        clock: &clock,
        lock: &lock,
        trusted,
        entries: &entries,
        files: &files,
    };
    let gained = assign_all(&plan.assigns, &mut rows, &ctx);
    apply_statuses(&plan.statuses, &mut rows, &clock);
    apply_sets(&plan.sets, &mut rows);
    let expired = expire(&mut rows, &plan.touched(), &clock);
    let changed: Vec<String> = rows
        .iter()
        .filter(|(id, r)| before.get(*id) != Some(&bytes(r)))
        .map(|(id, _)| id.clone())
        .collect();
    for id in &changed {
        let Some(row) = rows.get_mut(id) else {
            continue;
        };
        if gained.contains(id) {
            row.insert("folded_at".to_owned(), json!(clock.at));
        }
        fsutil::atomic_write(&paths.ledger.join(format!("{id}.json")), &bytes(row))
            .map_err(|e| io_die(&e))?;
    }
    let (consumed, rejected) = move_files(&paths, &files.seen, &found.malformed)?;
    let report = Report {
        th,
        wall,
        today: clock.today(),
    };
    // Changed rows, plus every big, reopened, overdue or just-expired row, touched or not.
    let listed: Vec<&String> = rows
        .iter()
        .filter(|(id, r)| {
            changed.contains(id)
                || expired.contains(id)
                || report.big(r)
                || r.get("status").and_then(Value::as_str) == Some("reopened")
                || report.overdue(r)
        })
        .map(|(id, _)| id)
        .collect();
    let items: Vec<Value> = listed
        .iter()
        .filter_map(|id| rows.get(*id).map(|r| report.item(id, r, &expired)))
        .collect();
    Ok(emit(&json!({
        "at": clock.at, "rows": items, "consumed": consumed, "rejected": rejected,
        "expired": expired,
    })))
}
