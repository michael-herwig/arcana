//! `finalize route`: which step a finalize re-enters at, from git and the forge only.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::common::{Res, Usage, cur_branch, detached, echo, ls_remote, rev, same_work};
use crate::forge::reads::{full_suite_run, own_dispatch_runs, pr_for};
use crate::forge::{detect, probe};
use crate::git;
use crate::py::{py_strip, repr, splitlines};
use crate::refs::{armed_for, trunk};
use crate::state::homes::Homes;
use crate::state::homes::homes;
use crate::state::memory::find_memory;
use crate::state::worktrees::{RefKind, backup_refs};

fn opt_value(value: Option<&str>) -> Value {
    value.map_or(Value::Null, |v| json!(v))
}

fn is_green(run: &Map<String, Value>) -> bool {
    run.get("status").and_then(Value::as_str) == Some("completed")
        && run.get("conclusion").and_then(Value::as_str) == Some("success")
}

/// True when an inert backup ref of `branch` holds the work of `tip` in other commits, so a
/// finished finalize published `tip`. A plain rebase of the backup is no recomposition.
fn released(root: &Path, remote: &str, branch: &str, tip: &str) -> bool {
    let target =
        trunk(root, remote).and_then(|name| rev(root, &format!("refs/remotes/{remote}/{name}")));
    target.is_some_and(|target| {
        backup_refs(root).iter().any(|backup| {
            backup.kind == RefKind::Inert
                && backup.branch.as_deref() == Some(branch)
                && older_than_release(root, &backup.full, tip)
                && recomposed(root, &target, &backup.sha, tip)
                && same_work(root, &target, &backup.sha, tip)
        })
    })
}

/// True when `tip` was committed before its backup ref got the inert name. The rename is the ref's
/// last reflog entry; without one there is no proof.
fn older_than_release(root: &Path, reference: &str, tip: &str) -> bool {
    let selector = ["log", "-g", "-1", "--date=unix", "--format=%gd", reference];
    let renamed = git::run(root, &selector).stdout;
    let committed = git::run(root, &["log", "-1", "--format=%ct", tip]).stdout;
    let renamed = renamed
        .rsplit_once("@{")
        .and_then(|(_, at)| py_strip(at).strip_suffix('}')?.parse::<u64>().ok());
    let committed = py_strip(&committed).parse::<u64>().ok();
    committed.is_some_and(|at| renamed.is_some_and(|end| at <= end))
}

/// True when `tip` is more than `series` rebased as it was: a rebase keeps author dates and subjects.
fn recomposed(root: &Path, target: &str, series: &str, tip: &str) -> bool {
    let log = |rev: &str| {
        let range = format!("{target}..{rev}");
        git::run(root, &["log", "--format=%at %s", &range]).stdout
    };
    let (old, new) = (log(series), log(tip));
    let old = splitlines(&old);
    splitlines(&new).iter().any(|commit| !old.contains(commit))
}

/// The re-entry chain of finalize.md: published rewrite or fresh pre-flight, then the step.
///
/// # Errors
/// A bad `--remote` value.
pub(super) fn route(
    root: &Path,
    remote: &str,
    full_suite: Option<&str>,
    gate_passed: Option<&str>,
) -> Result<Res, Usage> {
    if remote.starts_with('-') {
        return Err(Usage(format!("invalid remote name: {}", repr(remote))));
    }
    let Some(branch) = cur_branch(root) else {
        return Ok(detached(
            "route",
            "HEAD is detached: there is no branch to route.",
            "git switch <branch>, then re-run.",
        ));
    };
    let armed = armed_for(root, &branch);
    let local = rev(root, &format!("refs/heads/{branch}"));
    let (rc, found, err) = ls_remote(root, remote, &[&format!("refs/heads/{branch}")]);
    let remote_sha = if rc == 0 {
        found.get(&format!("refs/heads/{branch}")).cloned()
    } else {
        None
    };
    let published = local.as_deref().is_some_and(|tip| {
        remote_sha.as_deref() == Some(tip)
            && (armed || gate_passed == Some(tip) || released(root, remote, &branch, tip))
    });
    let mut res = Res::new();
    res.insert("ok".into(), json!(true));
    res.insert("command".into(), json!("finalize route"));
    res.insert("branch".into(), json!(branch));
    res.insert("armed".into(), json!(armed));
    res.insert("local".into(), opt_value(local.as_deref()));
    res.insert("remote".into(), opt_value(remote_sha.as_deref()));
    res.insert("pr".into(), Value::Null);
    res.insert("run".into(), Value::Null);
    res.insert("full_suite".into(), Value::Null);
    res.insert("published_rewrite".into(), json!(published));
    res.insert(
        "start".into(),
        json!(if published {
            "RESUME_PUBLISHED"
        } else {
            "PREFLIGHT"
        }),
    );
    res.insert("step".into(), Value::Null);
    res.insert("rung".into(), Value::Null);
    res.insert(
        "acts".into(),
        json!(["force-push", "dispatch-and-read", "pull-request"]),
    );
    res.insert("gate_required".into(), json!(true));
    if rc != 0 {
        res.insert("remote_error".into(), json!(echo(&err)));
    }
    match remote_sha {
        Some(sha) if published => {
            resume(root, &branch, &sha, full_suite, gate_passed, &mut res);
        }
        _ => {}
    }
    Ok(res)
}

/// The suite row in effect: `--full-suite`, else the Pointers `Full suite:` row.
fn suite_row(full_suite: Option<&str>, homes: &Homes) -> Option<String> {
    full_suite
        .filter(|r| !r.is_empty())
        .map(str::to_owned)
        .or_else(|| homes.full_suite.as_ref().map(|v| v.value.clone()))
        .filter(|r| !r.is_empty())
}

/// `RESUME_PUBLISHED`: no rewrite, no force-push. The session-local gate flag is keyed on the pushed sha.
fn resume(
    root: &Path,
    branch: &str,
    remote_sha: &str,
    full_suite: Option<&str>,
    gate_passed: Option<&str>,
    res: &mut Res,
) {
    let passed = gate_passed.is_some_and(|g| !g.is_empty() && g == remote_sha);
    res.insert("gate_required".into(), json!(!passed));
    res.insert("acts".into(), json!(["dispatch-and-read", "pull-request"]));
    let hs = homes(find_memory(root).as_deref());
    let det = detect(root, Some(&hs));
    let pr_probe = probe(&det);
    let full = pr_probe.present && pr_probe.authenticated;
    res.insert(
        "rung".into(),
        json!(if full { "full" } else { "local-only" }),
    );
    let mut runs = Some(Vec::new());
    let mut pr = None;
    if full {
        pr = pr_for(root, &det, branch).filter(|p| {
            !matches!(
                p.get("state").and_then(Value::as_str),
                Some("MERGED" | "CLOSED")
            )
        });
        runs = own_dispatch_runs(root, &det, remote_sha, branch);
    }
    let mut suite = None;
    if let (Some(row), true) = (suite_row(full_suite, &hs), full) {
        let (workflow, job) = row.split_once(':').unwrap_or((&row, ""));
        let mut state = full_suite_run(
            root,
            &det,
            remote_sha,
            branch,
            workflow,
            Some(job).filter(|j| !j.is_empty()),
        );
        state.insert("row".into(), json!(row));
        suite = Some(state);
    }
    res.insert("pr".into(), pr.clone().map_or(Value::Null, Value::Object));
    res.insert(
        "full_suite".into(),
        suite.clone().map_or(Value::Null, Value::Object),
    );
    let listed = runs
        .as_ref()
        .map(|r| r.iter().cloned().map(Value::Object).collect());
    res.insert("runs".into(), listed.map_or(Value::Null, Value::Array));
    let Some(runs) = runs else {
        res.insert("step".into(), json!("UNKNOWN"));
        res.insert("run".into(), Value::Null);
        res.insert(
            "reason".into(),
            json!("the read of finalize's own runs failed: never treated as 'no run' (no dispatch from an unread state)"),
        );
        return;
    };
    let shown = runs.iter().find(|r| !is_green(r)).or_else(|| runs.first());
    res.insert(
        "run".into(),
        shown.cloned().map_or(Value::Null, Value::Object),
    );
    res.insert(
        "step".into(),
        json!(pick_step(&runs, suite.as_ref(), pr.as_ref())),
    );
}

/// `DISPATCH` (no own run), `WATCH` (a run or the suite not green), `FLIP` (green, PR draft or absent), `POST`.
fn pick_step(
    runs: &[Map<String, Value>],
    suite: Option<&Map<String, Value>>,
    pr: Option<&Map<String, Value>>,
) -> &'static str {
    let green = runs.iter().filter(|r| is_green(r)).count();
    let suite_red = suite.is_some_and(|s| s.get("state").and_then(Value::as_str) != Some("green"));
    let draft = pr.is_none_or(|p| p.get("draft").and_then(Value::as_bool).unwrap_or(false));
    if runs.is_empty() {
        "DISPATCH"
    } else if green < runs.len() || suite_red {
        "WATCH"
    } else if draft {
        "FLIP" // an absent PR is created before the flip: the caller sees pr null
    } else {
        "POST"
    }
}
