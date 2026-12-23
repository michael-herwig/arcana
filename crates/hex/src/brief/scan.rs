//! Where a plan stands: which chains are done, merged, failed, stranded or ready.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::invocation;
use crate::py::shlex_quote;
use crate::worktree::graph::{Chain, ChainState, Graph, Progress, chain_state, progress};

/// `standard-high` for a chain marked `hard`, else `standard`.
pub(super) fn chain_class(chain: &Chain) -> &'static str {
    if chain.marks.iter().any(|m| m == "hard") {
        "standard-high"
    } else {
        "standard"
    }
}

fn level(id: &str, after: &HashMap<&str, &[String]>, memo: &mut HashMap<String, usize>) -> usize {
    if let Some(n) = memo.get(id) {
        return *n;
    }
    let deps = after.get(id).copied().unwrap_or_default();
    let n = 1 + deps
        .iter()
        .filter(|d| after.contains_key(d.as_str()))
        .map(|d| level(d, after, memo))
        .max()
        .unwrap_or(0);
    memo.insert(id.to_owned(), n);
    n
}

/// The most chains on one dependency level; `after` ids outside `chains` count as level 0.
pub(super) fn peak(chains: &[(&str, &[String])]) -> usize {
    let after: HashMap<&str, &[String]> = chains.iter().copied().collect();
    let mut memo = HashMap::new();
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for (id, _) in chains {
        *counts.entry(level(id, &after, &mut memo)).or_default() += 1;
    }
    counts.values().copied().max().unwrap_or(0)
}

/// A chain that is blocked by a failed one.
pub(crate) struct Stranded {
    pub(crate) id: String,
    pub(crate) blocked_by: Vec<String>,
}

/// The progress of a plan, derived from git and the plan alone.
pub(crate) struct Scan<'a> {
    pub(crate) complete: Vec<String>,
    pub(crate) merged: Vec<String>,
    pub(crate) failed: Vec<String>,
    pub(crate) stranded: Vec<Stranded>,
    /// Chains whose dependencies are complete, with their first open step, critical path first.
    pub(crate) ready: Vec<(&'a Chain, String)>,
    /// Every chain with steps left, with those steps.
    pub(crate) open: Vec<(&'a Chain, Vec<String>)>,
    /// Steps not done on open chains.
    pub(crate) remaining: usize,
    pub(crate) done: HashSet<String>,
    /// The newest commit of each committed step.
    pub(crate) commits: HashMap<String, String>,
    /// `(step, sha)` of the open steps a commit names without saying whose step it is.
    pub(crate) unscoped: Vec<(String, String)>,
    pub(crate) states: HashMap<String, ChainState>,
}

/// Classifies every chain of `g` (`brief._scan`).
pub(crate) fn scan<'a>(root: &Path, g: &'a Graph) -> Scan<'a> {
    let Progress {
        done,
        commits,
        unscoped,
    } = progress(root, g);
    let states = chain_state(root, g, Some(&done));
    let mut s = Scan {
        complete: Vec::new(),
        merged: Vec::new(),
        failed: Vec::new(),
        stranded: Vec::new(),
        ready: Vec::new(),
        open: Vec::new(),
        remaining: 0,
        done: HashSet::new(),
        commits,
        unscoped,
        states: HashMap::new(),
    };
    let mut bad: HashSet<&str> = HashSet::new();
    for c in &g.chains {
        let Some(st) = states.get(&c.id) else {
            continue;
        };
        if st.failed {
            s.failed.push(c.id.clone());
            bad.insert(&c.id);
            continue;
        }
        if st.merged {
            s.merged.push(c.id.clone());
            continue;
        }
        let remaining: Vec<String> = c
            .steps
            .iter()
            .filter(|x| !done.contains(*x))
            .cloned()
            .collect();
        if remaining.is_empty() {
            s.complete.push(c.id.clone());
            continue;
        }
        let blockers: Vec<String> = c
            .depends_on
            .iter()
            .filter(|d| bad.contains(d.as_str()))
            .cloned()
            .collect();
        if !blockers.is_empty() {
            s.stranded.push(Stranded {
                id: c.id.clone(),
                blocked_by: blockers,
            });
            bad.insert(&c.id);
            continue;
        }
        if let Some(first) = remaining.first()
            && c.depends_on
                .iter()
                .all(|d| states.get(d).is_some_and(|x| x.complete))
        {
            s.ready.push((c, first.clone()));
        }
        s.remaining += remaining.len();
        s.open.push((c, remaining));
    }
    let crit = &g.critical_path;
    s.ready.sort_by_key(|(c, _)| {
        let at = crit.iter().position(|x| *x == c.id);
        (at.is_none(), at.unwrap_or(0))
    });
    s.done = done;
    s.states = states;
    s
}

/// The step agent's one command, every word shell-quoted.
pub(crate) fn brief_command(root: &Path, plan: &str, step: &str) -> String {
    format!(
        "{} --root {} brief {} {}",
        invocation::prefix(),
        shlex_quote(&root.to_string_lossy()),
        shlex_quote(plan),
        shlex_quote(step)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_counts_the_widest_dependency_level() {
        let a: Vec<String> = Vec::new();
        let ca = vec!["a".to_owned()];
        let chains = [
            ("a", a.as_slice()),
            ("b", a.as_slice()),
            ("c", ca.as_slice()),
        ];
        assert_eq!(peak(&chains), 2);
    }
}
