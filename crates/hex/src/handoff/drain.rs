//! The discussion a `/hex-discuss` drain just closed, and the step that follows it.

use std::path::Path;
use std::time::SystemTime;

use serde_json::{Map, Value};

use crate::git;
use crate::py::{py_strip, read_text, splitlines};
use crate::state::dossier::bounded;

/// The paths the last commit touched, relative to `root`; empty without one.
fn last_commit(root: &Path) -> Vec<String> {
    let ran = git::run(
        root,
        &[
            "show",
            "-z",
            "--name-only",
            "--format=",
            "--relative",
            "HEAD",
        ],
    );
    ran.stdout
        .split('\0')
        .map(|path| path.trim_start_matches('\n').to_owned())
        .filter(|path| !path.is_empty())
        .collect()
}

/// Path and State of the newest drained discussion of `st` that is uncommitted or in the last commit.
/// An older one was drained by an earlier run, so it says nothing about this one.
fn drained<'a>(root: &Path, st: &'a Map<String, Value>) -> Option<(&'a str, &'a str)> {
    let touched = last_commit(root);
    super::items(st, "discussions")
        .iter()
        .filter_map(|d| {
            let text = |key: &str| d.get(key).and_then(Value::as_str);
            let (path, state) = (text("path")?, text("state")?);
            let closed = matches!(text("state_word"), Some("handed-off" | "parked"));
            let fresh = text("git") != Some("clean") || touched.iter().any(|t| t == path);
            (closed && fresh).then_some((path, state))
        })
        .max_by_key(|(path, _)| {
            std::fs::metadata(root.join(path))
                .and_then(|meta| meta.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH)
        })
}

/// The text of the first `# ` heading without its `Discussion:` label.
fn title(root: &Path, path: &str) -> Option<String> {
    let text = read_text(&root.join(path)).ok()?;
    let heading = splitlines(&text)
        .into_iter()
        .find_map(|line| line.strip_prefix("# "))?;
    let title = py_strip(heading);
    let title = py_strip(title.strip_prefix("Discussion:").unwrap_or(title));
    Some(bounded(title).trim_matches('"').to_owned())
}

/// The token and decision that close a `/hex-discuss` run. A discussion resolves no plan, so the plans
/// never decide them.
pub(super) fn token_and_decision(root: &Path, st: &Map<String, Value>) -> (String, String) {
    let Some((path, state)) = drained(root, st) else {
        return (
            "IDLE".to_owned(),
            "Take the `Next:` line of the drain, if it has one.".to_owned(),
        );
    };
    let target = state.split('\u{2192}').nth(1).map_or("", py_strip);
    let decision = match target {
        "plan" => {
            let title = title(root, path).unwrap_or_else(|| "the discussion".to_owned());
            format!("Run /hex-plan \"{title}, per {path}\".")
        }
        "architect" => format!("Run /hex-architect {path}."),
        "loop" => format!("Run /hex-loop {path}."),
        "context" => "Run /hex-init.".to_owned(),
        _ => format!("None: {path} is {state}."),
    };
    ("DISCUSSION-DRAINED".to_owned(), decision)
}
