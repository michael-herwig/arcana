//! `hex status [--dossier PATH --tier TIER] [--json]`.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::console::activity::lock::pid_alive;
use crate::console::hub::Hub;
use crate::console::inbox::{FrameContext, Inbox, InboxFilter};
use crate::console::model::{InboxState, Registration};
use crate::console::{Config, paths, runfiles};
use crate::envelope::Outcome;
use crate::git;
use crate::invocation;
use crate::py::rel;
use crate::state::homes::homes;
use crate::state::worktrees::{BackupRef, RefKind, backup_refs, worktrees};
use crate::state::{discussions::discussions, goals::goals, memory::find_memory};
use crate::state::{dossier::dossier as check_dossier, plans::active_plan_pointers};
use crate::state::{plans::open_plans, plans::plans};

/// The JSON value of a state record. Every record serialised here is a plain
/// struct or list of strings, numbers and booleans with string map keys, so
/// `to_value` cannot fail; `Null` is the unreachable fallback.
fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// Frames the `console` key carries at most.
const CONSOLE_FRAMES: usize = 5;
/// The registration schema version this reader understands.
const REGISTRATION_VERSION: u32 = 1;

/// The `console` key of `status` and `next` JSON: `{url, pending, items}` for
/// the newest live console server registered for `worktree`, `None` without
/// one. Reads run files only: no socket opens, no item changes state.
pub(crate) fn console_key(worktree: &Path) -> Option<Value> {
    let common_dir = paths::common_dir(worktree).ok()?;
    let worktree = dunce::canonicalize(worktree).ok()?;
    let registration = fs::read_dir(paths::servers_dir(&common_dir))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            runfiles::read_versioned::<Registration>(&entry.path(), REGISTRATION_VERSION).ok()
        })
        .filter(|found| {
            pid_alive(found.pid)
                && dunce::canonicalize(&found.worktree).is_ok_and(|dir| dir == worktree)
        })
        .max_by(|left, right| left.started.cmp(&right.started))?;
    let mut config = Config::new(&worktree, &common_dir);
    config.read_only = true;
    config.server_id.clone_from(&registration.server_id);
    config.port = registration.port;
    let inbox = Inbox::new(&config, Arc::new(Hub::new()));
    if let Some(session) = &registration.session_id {
        inbox.bind(session).ok()?;
    }
    let page = inbox
        .list(&InboxFilter {
            state: Some(InboxState::Pending),
            limit: CONSOLE_FRAMES,
            cursor: None,
        })
        .ok()?;
    let context = FrameContext {
        port: registration.port,
        anchor_state: None,
        redelivery: false,
    };
    let items: Vec<String> = page
        .items
        .iter()
        .map(|item| inbox.frame(item, &context))
        .collect();
    Some(json!({
        "url": format!("http://127.0.0.1:{}/", registration.port),
        "pending": page.total,
        "items": items,
    }))
}

/// Builds the `status` answer for the project at `root`; `dossier` and `tier`
/// name an optional `/hex-architect` dossier check.
#[must_use]
pub(crate) fn status(root: &Path, dossier: Option<&str>, tier: Option<&str>) -> Outcome {
    let memory = find_memory(root);
    // Homes resolve against the directory that holds `.agents/`.
    let root = memory
        .as_deref()
        .and_then(|file| file.ancestors().nth(3))
        .unwrap_or(root);
    let hs = homes(memory.as_deref());
    let branch = git::current_branch(root);
    let discs = discussions(root, &hs);
    let refs = backup_refs(root);
    let armed: Vec<&BackupRef> = refs
        .iter()
        .filter(|r| r.kind == RefKind::Armed && r.branch == branch)
        .collect();
    let ps = plans(root, &hs);
    let open = open_plans(&ps);
    let gs = goals(root, &hs);
    let wts = worktrees(root);
    let locking: Vec<&str> = discs
        .iter()
        .filter(|d| d.locks)
        .map(|d| d.path.as_str())
        .collect();
    let count = |kind| refs.iter().filter(|r| r.kind == kind).count();

    let mut result = Map::new();
    result.insert("ok".into(), json!(true));
    result.insert("command".into(), json!("status"));
    result.insert("root".into(), json!(root.to_string_lossy()));
    result.insert(
        "memory".into(),
        memory
            .as_deref()
            .map_or(Value::Null, |file| json!(rel(root, file))),
    );
    result.insert("homes".into(), to_value(&hs));
    result.insert("branch".into(), json!(branch));
    result.insert("plans".into(), to_value(&ps));
    result.insert("open_plans".into(), json!(open));
    result.insert(
        "active_plan_pointers".into(),
        to_value(&active_plan_pointers(root, memory.as_deref())),
    );
    result.insert("discussions".into(), to_value(&discs));
    result.insert(
        "edit_lock".into(),
        json!({ "locked": !locking.is_empty(), "by": locking }),
    );
    result.insert("backup_refs".into(), to_value(&refs));
    result.insert(
        "finalize_lock".into(),
        json!({
            "branch": branch,
            "armed": !armed.is_empty(),
            "ref": armed.first().map(|r| r.name.as_str()),
        }),
    );
    result.insert("goals".into(), to_value(&gs));
    result.insert("worktrees".into(), to_value(&wts));
    // `hex doctor` owns the guard probe; status stays free of it.
    result.insert(
        "guard".into(),
        json!({
            "state": "unknown",
            "reason": format!("run `{} doctor` for the guard state", invocation::prefix()),
        }),
    );
    result.insert(
        "counts".into(),
        json!({
            "plans": ps.len(),
            "open_plans": open.len(),
            "discussions": discs.len(),
            "locking_discussions": locking.len(),
            "armed_refs": count(RefKind::Armed),
            "inert_refs": count(RefKind::Inert),
            "goals": gs.len(),
            "worktrees": wts.len(),
        }),
    );
    if let Some(console) = console_key(root) {
        result.insert("console".into(), console);
    }
    if let Some(path) = dossier {
        let check = check_dossier(root, &hs, path, tier);
        let refused = !check.get("refusal").is_none_or(Value::is_null);
        result.insert("dossier".into(), check);
        result.insert("ok".into(), json!(!refused));
    }
    let lines = format_status(&result);
    Outcome::envelope(result, lines)
}

/// Python's `str()` of a JSON scalar, as `%s` renders it.
fn py_str(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => if *flag { "True" } else { "False" }.to_owned(),
        Some(other) => other.to_string(),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
    }
}

/// The text-mode lines of a `status` answer.
fn format_status(res: &Map<String, Value>) -> Vec<String> {
    let get = |key: &str| res.get(key).unwrap_or(&Value::Null);
    let str_of = |key: &str| res.get(key).and_then(Value::as_str);
    let mut out = vec![
        format!("root: {}", str_of("root").unwrap_or_default()),
        format!(
            "memory: {}",
            str_of("memory")
                .filter(|s| !s.is_empty())
                .unwrap_or("(none: shipped defaults)")
        ),
        format!(
            "branch: {}",
            str_of("branch")
                .filter(|s| !s.is_empty())
                .unwrap_or("(detached or not a git repo)")
        ),
    ];
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|s| py_str(Some(s)))
            .collect()
    };
    let lock = get("edit_lock");
    out.push(if lock.get("locked") == Some(&Value::Bool(true)) {
        format!("edit lock: LOCKED by {}", strings(&lock["by"]).join(", "))
    } else {
        "edit lock: none".to_owned()
    });
    let fl = get("finalize_lock");
    out.push(if fl.get("armed") == Some(&Value::Bool(true)) {
        format!("finalize lock: ARMED {}", py_str(fl.get("ref")))
    } else {
        "finalize lock: none".to_owned()
    });
    let open = strings(get("open_plans")).join(", ");
    out.push(format!(
        "open plans: {}",
        if open.is_empty() { "none" } else { &open }
    ));
    let counts = get("counts")
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{k}={}", v.as_u64().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join(", ");
    out.push(format!("counts: {counts}"));
    if let Some(console) = res.get("console") {
        out.push(format!(
            "console: {} ({} pending)",
            py_str(console.get("url")),
            py_str(console.get("pending"))
        ));
    }
    if let Some(d) = res.get("dossier").filter(|d| truthy(Some(d))) {
        let refusal = d.get("refusal").filter(|r| truthy(Some(r)));
        out.push(format!(
            "dossier: {}",
            if refusal.is_some() {
                "REFUSED".to_owned()
            } else if truthy(d.get("engaged")) {
                "engaged".to_owned()
            } else {
                format!("free text ({})", py_str(d.get("reason")))
            }
        ));
        if let Some(r) = refusal {
            out.push(py_str(r.get("error")));
            out.push(py_str(r.get("fix")));
        } else if let Some(note) = text(d, "note").filter(|n| !n.is_empty()) {
            out.extend(note.split('\n').map(str::to_owned));
        } else if truthy(d.get("engaged")) {
            let ratified = &d["ratified"];
            let research = d["research"].as_array().map_or(0, Vec::len);
            out.push(format!(
                "  state: {}; ratified: {}; research paths: {research}",
                py_str(d.get("state")),
                if truthy(ratified.get("ok")) {
                    "ok".to_owned()
                } else {
                    py_str(ratified.get("reason"))
                }
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(extra: Value) -> Map<String, Value> {
        let mut base = json!({
            "root": "/r", "memory": null, "branch": null, "open_plans": ["a.md", "b.md"],
            "edit_lock": {"locked": true, "by": ["d.md"]},
            "finalize_lock": {"branch": "x", "armed": true, "ref": "backup/x-pre-finalize"},
            "counts": {"plans": 2, "goals": 0},
        });
        if let (Some(b), Value::Object(e)) = (base.as_object_mut(), extra) {
            b.extend(e);
        }
        base.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn text_lines_follow_the_spine() {
        let lines = format_status(&result(json!({})));
        assert_eq!(
            lines,
            [
                "root: /r",
                "memory: (none: shipped defaults)",
                "branch: (detached or not a git repo)",
                "edit lock: LOCKED by d.md",
                "finalize lock: ARMED backup/x-pre-finalize",
                "open plans: a.md, b.md",
                "counts: plans=2, goals=0",
            ]
        );
    }

    #[test]
    fn a_console_key_adds_one_line_after_the_counts() {
        let console = json!({"console": {"url": "http://127.0.0.1:9/", "pending": 2, "items": []}});
        let lines = format_status(&result(console));
        assert_eq!(lines[7], "console: http://127.0.0.1:9/ (2 pending)");
        assert_eq!(lines.len(), 8);
    }

    #[test]
    fn dossier_lines_cover_refused_note_and_engaged() {
        let refused = json!({"dossier": {"refusal": {"error": "E", "fix": "F"}}});
        assert_eq!(
            format_status(&result(refused))[7..],
            ["dossier: REFUSED", "E", "F"]
        );
        let note =
            json!({"dossier": {"refusal": null, "engaged": false, "reason": "r", "note": "a\nb"}});
        assert_eq!(
            format_status(&result(note))[7..],
            ["dossier: free text (r)", "a", "b"]
        );
        let engaged = json!({"dossier": {"refusal": null, "engaged": true, "note": "", "state": "ratified",
            "ratified": {"ok": false, "reason": "why"}, "research": [1, 2]}});
        assert_eq!(
            format_status(&result(engaged))[7..],
            [
                "dossier: engaged",
                "  state: ratified; ratified: why; research paths: 2"
            ]
        );
    }
}
