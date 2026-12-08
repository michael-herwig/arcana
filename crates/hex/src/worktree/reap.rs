//! `worktree reap`: remove merged, clean pipeline worktrees (`hexlib/worktree.py`, "reap").

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::cmd::{err, git, head, is_anc, real, rev};
use super::commit::plan_files;
use super::graph::{chain_state, graph, messages};
use super::names::{
    PIPE_BRANCH_RE, WAVE, abspath, feature_branch, feature_name_error, plan_slug, recorded_feature,
};
use super::planfile::mark_merged;
use crate::plan::parse::read;
use crate::py::{py_strip, splitlines};
use crate::state::homes::homes;
use crate::state::memory::find_memory;
use crate::state::worktrees::{Worktree, worktrees};

/// Without a plan: the recorded feature branch of the plan with this slug, else `hex/<slug>`.
fn feature_for_slug(root: &Path, slug: &str) -> String {
    let home = homes(find_memory(root).as_deref())
        .path(root, "plans")
        .unwrap_or_else(|| root.to_path_buf());
    let files = plan_files(&home);
    for p in files {
        if plan_slug(&p) == slug
            && let Some((name, _)) = recorded_feature(&read(&p))
            && feature_name_error(root, &name).is_none()
        {
            return name;
        }
    }
    feature_branch(slug)
}

/// Why a pipeline worktree stays, `None` when it is merged, complete and clean.
fn keep_reason(
    root: &Path,
    w: &Worktree,
    tip: Option<&str>,
    feature_tip: &str,
    incomplete: bool,
) -> Option<String> {
    if !tip.is_some_and(|t| is_anc(root, t, feature_tip)) {
        return Some("not merged".to_owned());
    }
    if incomplete {
        return Some("incomplete: steps not done".to_owned());
    }
    let wt_path = Path::new(&w.path);
    if w.prunable || !wt_path.is_dir() {
        return Some("worktree directory is missing; pruned, branch kept".to_owned());
    }
    let st = git(wt_path, &["status", "--porcelain"]);
    if !st.success() {
        return Some(format!("git status failed: {}", err(&st)));
    }
    let dirty: Vec<String> = splitlines(&st.stdout)
        .into_iter()
        .filter(|ln| !py_strip(ln).is_empty())
        .map(|ln| ln.chars().skip(3).collect())
        .collect();
    let shown: Vec<&str> = dirty.iter().take(5).map(String::as_str).collect();
    (!dirty.is_empty()).then(|| format!("dirty: {}", shown.join(", ")))
}

fn kept(item: &Map<String, Value>, reason: String) -> Value {
    let mut out = item.clone();
    out.insert("reason".to_owned(), Value::from(reason));
    Value::Object(out)
}

/// Removes the merged, clean pipeline worktrees of `plan`, or of every plan.
pub(crate) fn reap(root: &Path, plan: Option<&Path>) -> Map<String, Value> {
    let root = abspath(root);
    let mut res = Map::new();
    res.insert("ok".to_owned(), Value::Bool(true));
    res.insert("command".to_owned(), Value::from("worktree reap"));
    let (mut removed, mut kept_list): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    let mut marked: Vec<String> = Vec::new();
    let g = match plan.map(|p| graph(&root, p)) {
        Some(Err(invalid)) => {
            for key in ["removed", "kept", "marked"] {
                res.insert(key.to_owned(), json!([]));
            }
            res.insert("ok".to_owned(), Value::Bool(false));
            res.insert("errors".to_owned(), Value::Array(invalid.errors));
            return res;
        }
        Some(Ok(g)) => Some(g),
        None => None,
    };
    let home = real(
        &homes(find_memory(&root).as_deref())
            .path(&root, "worktrees")
            .unwrap_or_else(|| root.clone()),
    );
    let mut removed_branches: Vec<String> = Vec::new();
    let mut chain_of: HashMap<String, String> = HashMap::new();
    let mut complete: HashMap<String, bool> = HashMap::new();
    if let Some(g) = &g {
        chain_of = g
            .chains
            .iter()
            .map(|c| (c.branch.clone(), c.id.clone()))
            .collect();
        complete = chain_state(&root, g, None)
            .into_iter()
            .map(|(k, v)| (k, v.complete))
            .collect();
    }
    for w in worktrees(&root) {
        let Some(branch) = w.branch.as_deref().filter(|_| !w.primary) else {
            continue;
        };
        let Some(m) = PIPE_BRANCH_RE.captures(branch) else {
            continue;
        };
        let wt_path = Path::new(&w.path);
        // Compared by component: a `/` text prefix never matches a Windows path.
        let wt_real = real(wt_path);
        let in_home = wt_real != home && wt_real.starts_with(&home);
        if !in_home || g.as_ref().is_some_and(|g| m[1] != *g.slug) {
            continue;
        }
        let mut item = Map::new();
        item.insert("path".to_owned(), Value::from(w.path.as_str()));
        item.insert("branch".to_owned(), Value::from(branch));
        let feature = g
            .as_ref()
            .map_or_else(|| feature_for_slug(&root, &m[1]), |g| g.feature.clone());
        let tip = rev(&root, &head(branch));
        let Some(feature_tip) = rev(&root, &head(&feature)) else {
            kept_list.push(kept(&item, format!("feature branch {feature} missing")));
            continue;
        };
        // A fresh worktree based on merged work has a tip that is already an ancestor.
        let incomplete = chain_of
            .get(branch)
            .is_some_and(|id| complete.get(id) == Some(&false));
        if let Some(reason) = keep_reason(&root, &w, tip.as_deref(), &feature_tip, incomplete) {
            kept_list.push(kept(&item, reason));
            continue;
        }
        let mut r = git(&root, &["worktree", "remove", &w.path]);
        if !r.success() {
            // git refuses a clean tree holding a submodule
            r = git(&root, &["worktree", "remove", "--force", &w.path]);
        }
        if !r.success() {
            kept_list.push(kept(
                &item,
                format!("git worktree remove failed: {}", err(&r)),
            ));
            continue;
        }
        git(&root, &["branch", "-D", branch]); // merged was just verified
        removed.push(Value::Object(item));
        removed_branches.push(branch.to_owned());
    }
    git(&root, &["worktree", "prune"]);
    if let Some(g) = &g {
        let rows: Vec<String> = g
            .chains
            .iter()
            .filter(|c| c.id != WAVE && removed_branches.contains(&c.branch))
            .map(|c| c.id.clone())
            .collect();
        if !rows.is_empty() {
            marked = mark_merged(&g.path, &rows);
        }
    }
    res.insert("removed".to_owned(), Value::Array(removed));
    res.insert("kept".to_owned(), Value::Array(kept_list));
    res.insert("marked".to_owned(), json!(marked));
    res
}

/// The text lines of a `reap` answer.
pub(crate) fn reap_lines(res: &Map<String, Value>) -> Vec<String> {
    if res.get("ok") != Some(&Value::Bool(true)) {
        let errors = res
            .get("errors")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        return vec![format!("worktree reap: refused: {}", messages(errors))];
    }
    let list = |k: &str| -> Vec<&Value> {
        res.get(k)
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |a| a.iter().collect())
    };
    let text = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let mut out: Vec<String> = list("removed")
        .into_iter()
        .map(|x| format!("removed {} ({})", text(x, "path"), text(x, "branch")))
        .collect();
    out.extend(list("kept").into_iter().map(|x| {
        format!(
            "kept {} ({}): {}",
            text(x, "path"),
            text(x, "branch"),
            text(x, "reason")
        )
    }));
    let marked: Vec<String> = list("marked")
        .into_iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let shown = if marked.is_empty() {
        "(none)".to_owned()
    } else {
        marked.join(", ")
    };
    out.push(format!("marked merged: {shown}"));
    out
}
