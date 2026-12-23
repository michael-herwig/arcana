//! `worktree reap`: remove merged, clean pipeline worktrees (`hexlib/worktree.py`, "reap").

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::cmd::{err, git, head, is_anc, real, rev};
use super::graph::{Graph, chain_state, graph, messages};
use super::names::{
    PIPE_BRANCH_RE, WAVE, abspath, feature_branch, feature_name_error, recorded_feature,
    worktrees_home,
};
use super::planfile::{mark_merged, plan_of};
use crate::plan::parse::read;
use crate::py::{py_strip, splitlines};
use crate::state::worktrees::{Worktree, worktrees};

/// What a plan says about its pipeline worktrees.
struct Known {
    feature: String,
    /// Per pipeline branch, whether every step is done; empty for a plan that does not read.
    complete: HashMap<String, bool>,
}

impl Known {
    fn of_graph(root: &Path, g: &Graph) -> Self {
        let states = chain_state(root, g, None);
        Self {
            feature: g.feature.clone(),
            complete: g
                .chains
                .iter()
                .filter_map(|c| Some((c.branch.clone(), states.get(&c.id)?.complete)))
                .collect(),
        }
    }

    /// Without a plan argument: the plan `file`, else the default feature branch of `slug`.
    fn of_file(root: &Path, slug: &str, file: Option<&Path>) -> Self {
        if let Some(Ok(g)) = file.map(|p| graph(root, p)) {
            return Self::of_graph(root, &g);
        }
        let recorded = file
            .and_then(|p| recorded_feature(&read(p)))
            .map(|(name, _)| name)
            .filter(|name| feature_name_error(root, name).is_none());
        Self {
            feature: recorded.unwrap_or_else(|| feature_branch(slug)),
            complete: HashMap::new(),
        }
    }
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
    let home = real(&worktrees_home(&root));
    let mut removed_branches: Vec<String> = Vec::new();
    let mut plans: HashMap<String, Known> = HashMap::new();
    if let Some(g) = &g {
        plans.insert(g.slug.clone(), Known::of_graph(&root, g));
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
        let known = plans.entry(m[1].to_owned()).or_insert_with(|| {
            let file = plan_of(&root, wt_path, &m[1]);
            Known::of_file(&root, &m[1], file.as_deref())
        });
        let feature = &known.feature;
        let tip = rev(&root, &head(branch));
        let Some(feature_tip) = rev(&root, &head(feature)) else {
            kept_list.push(kept(&item, format!("feature branch {feature} missing")));
            continue;
        };
        // A fresh worktree based on merged work has a tip that is already an ancestor.
        let incomplete = known.complete.get(branch) == Some(&false);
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
