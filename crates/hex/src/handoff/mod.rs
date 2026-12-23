//! `hex handoff`: the closing block, state token, decision and evidence counts.
//!
//! Rendered only from the `status` answer; it narrates nothing. The token is the
//! first that holds of `FINALIZE-ARMED`, `DISCUSSION-LOCKED`, `PLANS-AMBIGUOUS`,
//! the open plan's lifecycle token, `IDLE`. `--mode hex-discuss` reports the drained
//! discussion in place of the plans, and a mode that resolves no plan is never
//! `PLANS-AMBIGUOUS`; every other mode is only echoed. A program plan and the open plans naming it count as one unit for ambiguity.

use std::path::Path;

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::git;
use crate::py::shlex_quote;
use crate::status::status;

mod drain;
mod program;

/// The modes of the skills that resolve no plan, so several open plans are no question to them.
/// `hex-discuss` is one too, and closes on its own token.
const PLANLESS: [&str; 4] = ["hex-architect", "hex-diagram", "hex-init", "hex-retro"];

/// Arguments of `hex handoff`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub(crate) struct Args {
    /// The mode of the skill that is closing.
    #[arg(long)]
    mode: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    json: bool,
}

impl Args {
    /// True when `--json` was given.
    pub(crate) fn json(&self) -> bool {
        self.json
    }
}

/// The evidence keys, in contract order.
const EVIDENCE_KEYS: [&str; 9] = [
    "plans_open",
    "pipelines_failed",
    "pipelines_pending",
    "pipelines_merged",
    "discussions_locking",
    "armed_refs",
    "inert_refs",
    "worktrees",
    "goals_open",
];

/// The token and decision of a plan state, `None` for a state with no token.
fn plan_step(state: &str) -> Option<(&'static str, &'static str)> {
    Some(match state {
        "planning" => ("PLAN-PLANNING", "Approve the plan {}?"),
        "plan-approved" => ("PLAN-APPROVED", "Run /hex-execute {}."),
        "executing" => ("PLAN-EXECUTING", "Resume /hex-execute {}"),
        "review" => ("PLAN-REVIEW", "Run /hex-review on {}."),
        "landing" => ("PLAN-LANDING", "Confirm the landing of {}."),
        _ => return None,
    })
}

fn items<'a>(st: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    st.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn strings(values: &[Value]) -> Vec<&str> {
    values.iter().filter_map(Value::as_str).collect()
}

fn count(st: &Value, group: &str, key: &str) -> u64 {
    st.get(group)
        .and_then(|g| g.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// `finalize.md > Backup-ref lifecycle`: the one command that releases the lock.
fn release_command(root: &Path, st: &Map<String, Value>) -> String {
    let lock = st.get("finalize_lock");
    let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").to_owned();
    let reference = text(lock.and_then(|l| l.get("ref")));
    let branch = text(st.get("branch"));
    let sha = items(st, "backup_refs")
        .iter()
        .find(|r| r.get("name").and_then(Value::as_str) == Some(reference.as_str()))
        .map_or("", |r| r.get("sha").and_then(Value::as_str).unwrap_or(""));
    let ran = git::run(
        root,
        &["rev-parse", "--short", &format!("refs/heads/{reference}")],
    );
    let short = ran.stdout.trim();
    let short = if ran.success() && !short.is_empty() {
        short.to_owned()
    } else {
        sha.chars().take(7).collect()
    };
    format!(
        "git branch -m {} {}",
        shlex_quote(&format!("backup/{branch}-pre-finalize")),
        shlex_quote(&format!("backup/{branch}-{short}"))
    )
}

/// The evidence counts and the failed-pipeline total over the open plans.
fn evidence(st: &Map<String, Value>) -> (Map<String, Value>, u64) {
    let open = strings(items(st, "open_plans"));
    let mut pipe = [0_u64; 3];
    for plan in items(st, "plans") {
        let path = plan.get("path").and_then(Value::as_str).unwrap_or("");
        if open.contains(&path) {
            for (slot, key) in pipe.iter_mut().zip(["failed", "pending", "merged"]) {
                *slot += count(plan, "pipeline_status", key);
            }
        }
    }
    let counts = Value::Object(st.clone());
    let goals_open = items(st, "goals")
        .iter()
        .filter(|g| g.get("open").and_then(Value::as_u64).unwrap_or(0) > 0)
        .count() as u64;
    let values = [
        count(&counts, "counts", "open_plans"),
        pipe[0],
        pipe[1],
        pipe[2],
        count(&counts, "counts", "locking_discussions"),
        count(&counts, "counts", "armed_refs"),
        count(&counts, "counts", "inert_refs"),
        count(&counts, "counts", "worktrees"),
        goals_open,
    ];
    let map = EVIDENCE_KEYS
        .iter()
        .zip(values)
        .map(|(key, value)| ((*key).to_owned(), json!(value)))
        .collect();
    (map, pipe[0])
}

/// The token and decision of the state `st` for a run in `mode`.
fn token_and_decision(
    root: &Path,
    st: &Map<String, Value>,
    failed: u64,
    mode: Option<&str>,
) -> (String, String) {
    let open = strings(items(st, "open_plans"));
    let pointers: Vec<&str> = items(st, "active_plan_pointers")
        .iter()
        .filter_map(|p| p.get("path").and_then(Value::as_str))
        .filter(|p| !p.is_empty())
        .collect();
    let flag = |group: &str, key: &str| {
        st.get(group)
            .and_then(|g| g.get(key))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    if flag("finalize_lock", "armed") {
        let branch = st.get("branch").and_then(Value::as_str).unwrap_or("None");
        return (
            "FINALIZE-ARMED".to_owned(),
            format!(
                "Re-enter /hex-finalize on {branch}, or release the lock: {}",
                release_command(root, st)
            ),
        );
    }
    if flag("edit_lock", "locked") {
        let by = st
            .get("edit_lock")
            .and_then(|l| l.get("by"))
            .and_then(Value::as_array)
            .map_or_else(String::new, |a| strings(a).join(", "));
        return (
            "DISCUSSION-LOCKED".to_owned(),
            format!("Settle or park the discussion {by} before any edit."),
        );
    }
    if mode == Some("hex-discuss") {
        return drain::token_and_decision(root, st);
    }
    let roles = program::roles(root, items(st, "plans"));
    let open_units = program::units(&roles, &open);
    let pointer_units = program::units(&roles, &pointers);
    if open_units.len() > 1 || pointer_units.len() > 1 {
        if mode.is_some_and(|m| PLANLESS.contains(&m)) {
            return (
                "IDLE".to_owned(),
                "None: this run needs no active plan.".to_owned(),
            );
        }
        let names = if open_units.len() > 1 {
            &open_units
        } else {
            &pointer_units
        };
        return (
            "PLANS-AMBIGUOUS".to_owned(),
            format!("Name the active plan: {}.", names.join(", ")),
        );
    }
    if let [path] = open.as_slice() {
        let plan = items(st, "plans")
            .iter()
            .find(|p| p.get("path").and_then(Value::as_str) == Some(path));
        let state = plan.and_then(|p| p.get("state")).and_then(Value::as_str);
        if let Some(state) = state
            && let Some((token, decision)) = plan_step(state)
        {
            let mut decision = decision.replace("{}", path);
            if state == "executing" && failed > 0 {
                decision = format!("{decision} ({failed} failed pipelines)");
            }
            return (token.to_owned(), decision);
        }
    }
    ("IDLE".to_owned(), "None.".to_owned())
}

/// Runs `hex handoff`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let root = ctx.root();
    let st = match status(root, None, None) {
        Outcome::Envelope { result, .. } => result,
        refused => return refused,
    };
    let (ev, failed) = evidence(&st);
    let mode = args.mode.as_deref();
    let (token, decision) = token_and_decision(root, &st, failed, mode);
    let first = match mode {
        Some(m) if !m.is_empty() => format!("State: {token} ({m})"),
        _ => format!("State: {token}"),
    };
    let tail = ev
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ");
    let lines = vec![
        first,
        format!("Decision: {decision}"),
        format!("Evidence: {tail}"),
    ];
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("command".into(), json!("handoff"));
    out.insert("token".into(), json!(token));
    out.insert("mode".into(), json!(mode));
    out.insert("decision".into(), json!(decision));
    out.insert("evidence".into(), Value::Object(ev));
    out.insert("lines".into(), json!(lines));
    Outcome::envelope(out, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_state_is_idle_with_every_evidence_key_in_order() {
        let st = Map::new();
        let (ev, failed) = evidence(&st);
        assert_eq!(failed, 0);
        assert_eq!(
            ev.keys().map(String::as_str).collect::<Vec<_>>(),
            EVIDENCE_KEYS
        );
        let (token, decision) = token_and_decision(Path::new("."), &st, 0, None);
        assert_eq!((token.as_str(), decision.as_str()), ("IDLE", "None."));
    }

    #[test]
    fn plan_steps_cover_the_five_open_states_only() {
        assert_eq!(plan_step("review").map(|s| s.0), Some("PLAN-REVIEW"));
        assert_eq!(plan_step("done"), None);
    }
}
