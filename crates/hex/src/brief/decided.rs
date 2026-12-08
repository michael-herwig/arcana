//! The decisions a released step rests on: the `Decided:` and `Stale:` brief lines.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::git;
use crate::glob;
use crate::py::py_strip;
use crate::queue::fold;
use crate::queue::ledger;
use crate::queue::store;
use crate::queue::types::{EventKind, Folded};
use crate::rundir;

/// An applied decision that covers a step.
pub(super) struct Decided {
    id: String,
    option: String,
    /// The files its `blocks.paths` match that changed since its `base_sha`.
    stale: Vec<String>,
    /// Why `stale` could not be read; the brief then says so instead of staying silent.
    stale_unknown: Option<String>,
}

/// The decisions behind a step, or why they could not be read.
#[derive(Default)]
pub(super) struct Decisions {
    found: Vec<Decided>,
    unknown: Option<String>,
}

/// The applied decisions covering `<slug>/<step>`, read from the queue under
/// `root`; the changed paths are read in `worktree`. Empty outside a git
/// repository and without records; `unknown` names the failure when the queue
/// does not read or a record withholds the step.
pub(super) fn decided(root: &Path, worktree: &Path, slug: &str, step: &str) -> Decisions {
    let unknown = |why: String| Decisions {
        found: Vec::new(),
        unknown: Some(why),
    };
    // Outside a git repository there is no queue to read.
    let Ok(common_dir) = rundir::common_dir(root) else {
        return Decisions::default();
    };
    let lines = match ledger::trailers_for(root, &common_dir, &format!("{slug}/{step}")) {
        Ok(lines) => lines,
        Err(error) => return unknown(error.to_string()),
    };
    let records = match store::read_all(&common_dir) {
        Ok(records) => records,
        Err(error) => return unknown(error.to_string()),
    };
    let views = match fold::fold_all(&records, &fold::now()) {
        Ok(views) => views,
        Err(error) => return unknown(error.to_string()),
    };
    let found = lines
        .iter()
        .filter_map(|line| line.strip_prefix("Hex-Decided: "))
        .filter_map(|id| views.iter().find(|v| v.question.id == id))
        .filter_map(|view| {
            let option = view.answer.as_ref()?.option.clone();
            let (stale, stale_unknown) = match changed_paths(worktree, view) {
                Ok(paths) => (paths, None),
                Err(why) => (Vec::new(), Some(why)),
            };
            Some(Decided {
                id: view.question.id.clone(),
                option,
                stale,
                stale_unknown,
            })
        })
        .collect();
    Decisions {
        found,
        unknown: None,
    }
}

fn base_sha(view: &Folded) -> Option<&str> {
    view.events
        .iter()
        .find(|e| matches!(e.kind, EventKind::Proceeded | EventKind::Parked))
        .and_then(|e| e.data.get("base_sha"))
        .and_then(Value::as_str)
}

/// The paths `blocks.paths` of `view` match that differ between its `base_sha` and `HEAD`.
fn changed_paths(worktree: &Path, view: &Folded) -> Result<Vec<String>, String> {
    let patterns = &view.question.blocks.paths;
    let Some(base) = base_sha(view).filter(|_| !patterns.is_empty()) else {
        return Ok(Vec::new());
    };
    let out = git::run(
        worktree,
        &["diff", "--name-only", "--no-renames", base, "HEAD", "--"],
    );
    if !out.success() {
        return Err(format!(
            "git diff {base}..HEAD failed: {}",
            out.stderr.trim()
        ));
    }
    let mut paths: Vec<String> = py_strip(&out.stdout)
        .lines()
        .filter(|path| patterns.iter().any(|p| glob::matches(p, path, false)))
        .map(str::to_owned)
        .collect();
    paths.sort();
    Ok(paths)
}

/// The brief lines: `Decided: <id> → <option>`, then `Stale: <id> — re-read <paths>`
/// for each decision whose paths changed; `Decided: unknown (<why>)` when the
/// queue did not read and `Stale: <id> — unknown (<why>)` when a diff did not.
pub(super) fn lines(decisions: &Decisions) -> Vec<String> {
    let found = &decisions.found;
    let mut out: Vec<String> = found
        .iter()
        .map(|d| format!("Decided: {} → {}", d.id, d.option))
        .collect();
    if let Some(why) = &decisions.unknown {
        out.push(format!("Decided: unknown ({why})"));
    }
    out.extend(
        found
            .iter()
            .filter_map(|d| match (&d.stale_unknown, d.stale.is_empty()) {
                (Some(why), _) => Some(format!("Stale: {} — unknown ({why})", d.id)),
                (None, false) => Some(format!("Stale: {} — re-read {}", d.id, d.stale.join(", "))),
                (None, true) => None,
            }),
    );
    out
}

/// Adds `decided`, `stale` and `decided_unknown` to the brief's JSON answer when there is any.
pub(super) fn insert(res: &mut Map<String, Value>, decisions: &Decisions) {
    if let Some(why) = &decisions.unknown {
        res.insert("decided_unknown".to_owned(), Value::from(why.as_str()));
    }
    let found = &decisions.found;
    if found.is_empty() {
        return;
    }
    let decided: Vec<Value> = found
        .iter()
        .map(|d| json!({"id": d.id, "option": d.option}))
        .collect();
    res.insert("decided".to_owned(), Value::Array(decided));
    let stale: Vec<Value> = found
        .iter()
        .filter(|d| !d.stale.is_empty() || d.stale_unknown.is_some())
        .map(|d| match &d.stale_unknown {
            Some(why) => json!({"id": d.id, "paths": [], "unknown": why}),
            None => json!({"id": d.id, "paths": d.stale}),
        })
        .collect();
    if !stale.is_empty() {
        res.insert("stale".to_owned(), Value::Array(stale));
    }
}
