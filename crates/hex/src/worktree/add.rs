//! `worktree add`: create or update the worktree of one pipeline (`hexlib/worktree.py`, "add").

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value};

use super::cmd::{err, git, head, is_anc, real, registered, rev};
use super::graph::{Chain, ChainState, Graph, chain_state, graph, messages};
use super::names::{FeatureSource, abspath};
use super::planfile::{record_feature, remember_plan};
use crate::py::repr;

fn uniq(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in items {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// `git worktree add`, once more when concurrent adds contend on git locks.
fn worktree_add(root: &Path, args: &[&str]) -> crate::git::Output {
    let mut full = vec!["worktree", "add"];
    full.extend_from_slice(args);
    let r = git(root, &full);
    if r.success() { r } else { git(root, &full) }
}

/// Brings the dependency `tips` into the worktree `wt`; whether it changed.
fn reconcile(
    root: &Path,
    g: &Graph,
    chain: &Chain,
    wt: &Path,
    tips: &[String],
    owners: &[(String, Vec<String>)],
) -> Result<bool, String> {
    let head_sha = crate::py::py_strip(&git(wt, &["rev-parse", "HEAD"]).stdout).to_owned();
    let missing: Vec<&String> = tips
        .iter()
        .filter(|t| !is_anc(root, t, &head_sha))
        .collect();
    if missing.is_empty() {
        return Ok(false);
    }
    let names = uniq(
        missing
            .iter()
            .flat_map(|t| {
                owners
                    .iter()
                    .filter(|(k, _)| k == *t)
                    .flat_map(|(_, v)| v.clone())
            })
            .collect(),
    )
    .join(", ");
    let (branch_ref, feature_ref) = (head(&chain.branch), head(&g.feature));
    let mut log = vec![
        "log",
        "--no-merges",
        "--format=%H",
        &branch_ref,
        "--not",
        &feature_ref,
    ];
    log.extend(tips.iter().map(String::as_str));
    if !crate::py::py_strip(&git(root, &log).stdout).is_empty() {
        return Err(format!(
            "worktree has its own commits and lacks {names}; reconcile by hand"
        ));
    }
    let r = match missing.as_slice() {
        [only] if is_anc(root, &head_sha, only) => git(wt, &["merge", "--ff-only", only]),
        _ => {
            let message = format!("chore: bring {names} into {}", chain.id);
            let mut merge = vec![
                "merge",
                "--no-ff",
                "--no-verify",
                "--no-edit",
                "-m",
                &message,
            ];
            merge.extend(missing.iter().map(|t| t.as_str()));
            git(wt, &merge)
        }
    };
    if !r.success() {
        let found = git(wt, &["diff", "--name-only", "--diff-filter=U"]);
        let conflicts: Vec<&str> = crate::py::splitlines(&found.stdout)
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
        git(wt, &["merge", "--abort"]);
        let why = if conflicts.is_empty() {
            format!(": {}", err(&r))
        } else {
            format!(": conflicts in {}", conflicts.join(", "))
        };
        return Err(format!("merge of {names} into {} failed{why}", chain.id));
    }
    Ok(true)
}

fn set(res: &mut Map<String, Value>, key: &str, value: impl Into<Value>) {
    res.insert(key.to_owned(), value.into());
}

/// The commits the worktree of `chain` starts from, none an ancestor of another, and per commit
/// the names it stands for.
fn bases(
    root: &Path,
    chain: &Chain,
    states: &HashMap<String, ChainState>,
    feature: &str,
    feature_tip: &str,
) -> (Vec<(String, Vec<String>)>, Vec<String>) {
    let mut owners: Vec<(String, Vec<String>)> = Vec::new();
    let mut add_owner = |tip: String, name: String| match owners.iter_mut().find(|(k, _)| *k == tip)
    {
        Some((_, names)) => names.push(name),
        None => owners.push((tip, vec![name])),
    };
    if chain.depends_on.is_empty() && chain.external.is_empty() {
        add_owner(feature_tip.to_owned(), feature.to_owned());
    }
    // A met external dependency is part of the feature branch.
    for token in &chain.external {
        add_owner(feature_tip.to_owned(), token.clone());
    }
    for d in &chain.depends_on {
        let dep_tip = states
            .get(d)
            .filter(|s| s.exists)
            .and_then(|s| s.tip.clone());
        add_owner(dep_tip.unwrap_or_else(|| feature_tip.to_owned()), d.clone());
    }
    let all: Vec<String> = owners.iter().map(|(k, _)| k.clone()).collect();
    let tips: Vec<String> = all
        .iter()
        .filter(|t| !all.iter().any(|o| o != *t && is_anc(root, t, o)))
        .cloned()
        .collect();
    (owners, tips)
}

fn add_into(
    root: &Path,
    plan: &Path,
    pid: &str,
    res: &mut Map<String, Value>,
) -> Result<(), String> {
    let g =
        graph(root, plan).map_err(|i| format!("plan graph is invalid: {}", messages(&i.errors)))?;
    let Some(chain) = g.chain(pid) else {
        let ids: Vec<&str> = g.chains.iter().map(|c| c.id.as_str()).collect();
        return Err(format!(
            "unknown pipeline {}; pipelines: {}",
            repr(pid),
            ids.join(", ")
        ));
    };
    let feature = g.feature.clone();
    set(res, "branch", chain.branch.as_str());
    set(res, "path", chain.path.to_string_lossy().into_owned());
    set(res, "feature", feature.as_str());
    if g.federated {
        return Err(
            "federated plans run on the degraded path; see hex-execute/federation.md".to_owned(),
        );
    }
    let states = chain_state(root, &g, None);
    for d in &chain.depends_on {
        if let Some(st) = states.get(d)
            && (!st.complete || st.failed)
        {
            let failed = if st.failed { " (failed)" } else { "" };
            return Err(format!("dependency {d} is not complete{failed}"));
        }
    }
    if let Some(unmet) = states.get(&chain.id).and_then(|s| s.unmet.first()) {
        return Err(unmet.refusal());
    }
    if rev(root, &head(&feature)).is_none() {
        let r = git(root, &["branch", &feature, "HEAD"]);
        if !r.success() {
            return Err(format!("cannot create {feature} at HEAD: {}", err(&r)));
        }
    }
    if g.feature_source != FeatureSource::Recorded {
        record_feature(&g.path, &feature)?;
    }
    let feature_tip = rev(root, &head(&feature))
        .ok_or_else(|| format!("feature branch {feature} does not resolve"))?;
    let (owners, tips) = bases(root, chain, &states, &feature, &feature_tip);
    let base = tips.first().cloned().unwrap_or_default();
    set(res, "base", base.as_str());
    let path = chain.path.as_path();
    let mut entry = registered(root).remove(&real(path));
    if entry.as_ref().is_some_and(|e| e.prunable) {
        git(root, &["worktree", "prune"]);
        entry = None;
    }
    if let Some(e) = entry {
        if e.branch.as_deref() != Some(chain.branch.as_str()) {
            return Err(format!(
                "worktree {} is on branch {}, expected {}",
                path.display(),
                e.branch.as_deref().unwrap_or("None"),
                chain.branch
            ));
        }
    } else {
        if std::fs::symlink_metadata(path).is_ok() {
            return Err(format!(
                "{} exists and is not a registered worktree; it is left untouched",
                path.display()
            ));
        }
        // git on Windows reads a verbatim `\\?\` path as something else, and the add fails.
        let shown = dunce::simplified(path).to_string_lossy();
        let r = if rev(root, &head(&chain.branch)).is_some() {
            worktree_add(root, &[&shown, &chain.branch])
        } else {
            worktree_add(root, &["-b", &chain.branch, &shown, &base])
        };
        if !r.success() {
            return Err(format!("git worktree add failed: {}", err(&r)));
        }
        set(res, "created", true);
    }
    remember_plan(path, &g.path)?;
    let updated = reconcile(root, &g, chain, path, &tips, &owners)?;
    set(res, "updated", updated);
    Ok(())
}

/// Creates or updates the worktree of pipeline `pid` of `plan`.
pub(crate) fn add(root: &Path, plan: &Path, pid: &str) -> Map<String, Value> {
    let root = abspath(root);
    let mut res = Map::new();
    set(&mut res, "ok", false);
    set(&mut res, "command", "worktree add");
    set(&mut res, "pipeline", pid);
    for key in ["branch", "path", "base", "feature"] {
        set(&mut res, key, Value::Null);
    }
    set(&mut res, "created", false);
    set(&mut res, "updated", false);
    match add_into(&root, plan, pid, &mut res) {
        Ok(()) => set(&mut res, "ok", true),
        Err(error) => set(&mut res, "error", error),
    }
    res
}

/// The text line of an `add` answer.
pub(crate) fn add_lines(res: &Map<String, Value>) -> Vec<String> {
    let text = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let flag = |k: &str| res.get(k) == Some(&Value::Bool(true));
    let what = if flag("created") {
        "created"
    } else if flag("updated") {
        "updated"
    } else {
        "unchanged"
    };
    vec![format!(
        "worktree add: {} {what} on {} from {} ({})",
        text("pipeline"),
        text("branch"),
        text("base").chars().take(10).collect::<String>(),
        text("path")
    )]
}
