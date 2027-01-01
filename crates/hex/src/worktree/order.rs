//! `worktree merge-order`: the order and readiness of the pipeline merges
//! (`hexlib/worktree.py`, "merge-order").

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value, json};

use super::cmd::{git, head, rev};
use super::graph::{Graph, chain_state, graph, messages};
use super::names::abspath;
use crate::py::{fnmatchcase, py_strip, splitlines};

const GLOB_CHARS: [char; 3] = ['*', '?', '['];

/// True when `rel` (posix, relative) lies inside one of the declared entries: the entry itself,
/// a path below it, fnmatch with a glob character.
pub(crate) fn match_files(rel: &str, declared: &[String]) -> bool {
    for d in declared {
        let mut d = py_strip(d).trim_matches('`');
        while let Some(rest) = d.strip_prefix("./") {
            d = rest;
        }
        if d.is_empty() {
            continue;
        }
        let base = d.strip_suffix("/**").or_else(|| d.strip_suffix('/'));
        let hit = if base.is_none() && d.contains(GLOB_CHARS) {
            fnmatchcase(rel, d)
        } else {
            let base = base.unwrap_or(d);
            rel == base || rel.strip_prefix(base).is_some_and(|r| r.starts_with('/'))
        };
        if hit {
            return true;
        }
    }
    false
}

fn uniq(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in items {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// Chain ids producers first: by dependency depth (wave first), inside a depth the
/// critical path first, then table order.
fn order(g: &Graph) -> Vec<String> {
    fn level(g: &Graph, id: &str, depth: &mut HashMap<String, usize>) -> usize {
        if let Some(d) = depth.get(id) {
            return *d;
        }
        let deps = g.chain(id).map_or_default(|c| c.depends_on.clone());
        let d = deps
            .iter()
            .filter(|d| g.chain(d).is_some())
            .map(|d| level(g, d, depth))
            .max()
            .map_or(0, |m| m + 1);
        depth.insert(id.to_owned(), d);
        d
    }
    let mut depth = HashMap::new();
    let mut ids: Vec<(usize, bool, usize, usize, String)> = g
        .chains
        .iter()
        .enumerate()
        .map(|(pos, c)| {
            let at = g.critical_path.iter().position(|x| *x == c.id);
            (
                level(g, &c.id, &mut depth),
                at.is_none(),
                at.unwrap_or(0),
                pos,
                c.id.clone(),
            )
        })
        .collect();
    ids.sort();
    ids.into_iter().map(|(.., id)| id).collect()
}

/// The merge order and readiness of every chain of `plan`.
pub(crate) fn merge_order(root: &Path, plan: &Path) -> Map<String, Value> {
    let root = abspath(root);
    let mut res = Map::new();
    res.insert("ok".to_owned(), Value::Bool(false));
    res.insert("command".to_owned(), Value::from("worktree merge-order"));
    res.insert("feature".to_owned(), Value::Null);
    res.insert("order".to_owned(), json!([]));
    res.insert("chains".to_owned(), json!([]));
    let g = match graph(&root, plan) {
        Ok(g) => g,
        Err(invalid) => {
            res.insert("errors".to_owned(), Value::Array(invalid.errors));
            return res;
        }
    };
    res.insert("feature".to_owned(), Value::from(g.feature.as_str()));
    let states = chain_state(&root, &g, None);
    let feature_exists = rev(&root, &head(&g.feature)).is_some();
    let (mut ok, mut ids, mut rows) = (true, Vec::new(), Vec::new());
    // Chains on an unmet external dependency, their own or an earlier chain's: producers first.
    let mut held: HashSet<String> = HashSet::new();
    for cid in order(&g) {
        let (Some(c), Some(s)) = (g.chain(&cid), states.get(&cid)) else {
            continue;
        };
        let mut own: Vec<String> = Vec::new();
        if s.exists {
            let mut spec = vec![head(&c.branch), "--not".to_owned()];
            if feature_exists {
                spec.push(head(&g.feature));
            }
            spec.extend(
                c.depends_on
                    .iter()
                    .filter(|d| states.get(*d).is_some_and(|st| st.exists))
                    .filter_map(|d| g.chain(d))
                    .map(|dc| head(&dc.branch)),
            );
            let mut args = vec!["log", "--no-merges", "--name-only", "--format="];
            args.extend(spec.iter().map(String::as_str));
            let r = git(&root, &args);
            if r.success() {
                own = uniq(
                    splitlines(&r.stdout)
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .map(str::to_owned)
                        .collect(),
                );
            }
        }
        let stray: Vec<String> = own
            .iter()
            .filter(|x| !match_files(x, &c.files))
            .cloned()
            .collect();
        if !s.merged && (!s.unmet.is_empty() || c.depends_on.iter().any(|d| held.contains(d))) {
            held.insert(cid.clone());
        }
        let ready = s.exists
            && s.complete
            && !s.merged
            && !s.failed
            && stray.is_empty()
            && !held.contains(&cid);
        if s.complete && !stray.is_empty() {
            ok = false;
        }
        ids.push(Value::from(cid.as_str()));
        rows.push(json!({
            "id": cid, "branch": c.branch, "exists": s.exists, "complete": s.complete,
            "merged": s.merged, "failed": s.failed, "own_files": own, "out_of_set": stray,
            "ready": ready,
        }));
    }
    res.insert("ok".to_owned(), Value::Bool(ok));
    res.insert("order".to_owned(), Value::Array(ids));
    res.insert("chains".to_owned(), Value::Array(rows));
    res
}

/// The text lines of a `merge-order` answer.
pub(crate) fn merge_order_lines(res: &Map<String, Value>) -> Vec<String> {
    let chains = res
        .get("chains")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    if res.get("ok") != Some(&Value::Bool(true)) && chains.is_empty() {
        let errors = res
            .get("errors")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        return vec![format!(
            "worktree merge-order: refused: {}",
            messages(errors)
        )];
    }
    let text = |c: &Value, key: &str| c.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    let flag = |c: &Value, key: &str| c.get(key) == Some(&Value::Bool(true));
    let (mut out, mut ready) = (Vec::new(), Vec::new());
    for c in chains {
        let word = if flag(c, "failed") {
            "failed"
        } else if flag(c, "merged") && flag(c, "complete") {
            "merged"
        } else if !flag(c, "exists") {
            "missing"
        } else if !flag(c, "complete") {
            "incomplete"
        } else if flag(c, "ready") {
            ready.push(text(c, "branch"));
            "ready"
        } else {
            "blocked"
        };
        let stray: Vec<&str> = c
            .get("out_of_set")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let tail = if stray.is_empty() {
            String::new()
        } else {
            format!(" out of set: {}", stray.join(", "))
        };
        out.push(format!(
            "{} {} {word}{tail}",
            text(c, "id"),
            text(c, "branch")
        ));
    }
    if !ready.is_empty() {
        out.push(format!(
            "on {}, in order:",
            text(&Value::Object(res.clone()), "feature")
        ));
        out.extend(
            ready
                .iter()
                .map(|b| format!("git merge --no-ff --no-verify {b}")),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn declared_entries_match_exactly_by_prefix_and_by_glob() {
        let decl = s(&["a/", "`b/**`", "./c.rs", "d/*.rs", "", "e"]);
        for hit in [
            "a/x/y",
            "a",
            "b/z",
            "c.rs",
            "d/q.rs",
            "d/sub/q.rs",
            "e",
            "e/x",
        ] {
            assert!(match_files(hit, &decl), "{hit}");
        }
        for miss in ["ab", "c.rs.bak", "d/q.py", "ex", "bb/z"] {
            assert!(!match_files(miss, &decl), "{miss}");
        }
    }
}
