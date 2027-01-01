//! Plan and step state, read at call time from the spine's own readers: the
//! worktree graph, `Hex-Step:` trailers and ticked boxes, or the legacy
//! `| WP |` adapter.

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path};

use sha2::{Digest, Sha256};

use super::legacy;
use crate::brief::scan::scan;
use crate::console::error::Error;
use crate::console::http::safe;
use crate::console::model::{ActiveAgents, WorkState};
use crate::console::proto::{PlanStateData, StepStatus};
use crate::state::plans::pipeline_table;
use crate::worktree::graph::{graph, messages};
use crate::worktree::names::WAVE;

/// Lower-case hex SHA-256 of `bytes`.
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |out, byte| format!("{out}{byte:02x}"))
}

/// The text of the `.md` record at `rel` under `root`.
///
/// # Errors
/// `policy` for a non-`.md` path, an escape from `root`, a symlink, `.git` or a
/// file git ignores (the policy `/r/` applies); `not_found` for a missing file.
pub(super) fn read_record(root: &Path, rel: &str) -> Result<String, Error> {
    let path = Path::new(rel);
    if path.extension().is_none_or(|ext| ext != "md")
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(Error::policy(format!("{rel} is not a record path")));
    }
    safe::read_record(root, rel).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// One pipeline for the critical-path walk.
struct Node {
    id: String,
    weight: usize,
    deps: Vec<String>,
}

/// The longest dependency path by summed weight, ending at the heaviest node
/// (the last in table order on a tie); empty for no nodes.
fn longest_path(nodes: &[Node]) -> Vec<String> {
    fn best(
        nodes: &[Node],
        id: &str,
        memo: &mut HashMap<String, (usize, Vec<String>)>,
        seen: &mut Vec<String>,
    ) -> (usize, Vec<String>) {
        if let Some(hit) = memo.get(id) {
            return hit.clone();
        }
        let Some(node) = nodes.iter().find(|n| n.id == id) else {
            return (0, Vec::new());
        };
        // A cycle never reaches here from `graph`, but a legacy table is unchecked.
        if seen.iter().any(|s| s == id) {
            return (0, Vec::new());
        }
        seen.push(id.to_owned());
        let mut head = (0, Vec::new());
        for dep in &node.deps {
            let cand = best(nodes, dep, memo, seen);
            if cand.0 > head.0 {
                head = cand;
            }
        }
        seen.pop();
        head.1.push(id.to_owned());
        let out = (head.0 + node.weight.max(1), head.1);
        memo.insert(id.to_owned(), out.clone());
        out
    }
    let mut memo = HashMap::new();
    let mut top: (usize, Vec<String>) = (0, Vec::new());
    for node in nodes {
        let cand = best(nodes, &node.id, &mut memo, &mut Vec::new());
        if cand.0 >= top.0 {
            top = cand;
        }
    }
    top.1
}

fn finish(
    path: &str,
    pipelines: BTreeMap<String, WorkState>,
    steps: BTreeMap<String, StepStatus>,
    critical_path: Vec<String>,
) -> Result<PlanStateData, Error> {
    let mut data = PlanStateData {
        path: path.to_owned(),
        rev: String::new(),
        pipelines,
        steps,
        critical_path,
    };
    let bytes = serde_json::to_vec(&data)
        .map_err(|error| Error::internal(format!("plan state is not serialisable: {error}")))?;
    data.rev = Sha256::digest(&bytes)
        .iter()
        .fold(String::new(), |out, byte| format!("{out}{byte:02x}"));
    Ok(data)
}

/// A step not done is `active` while an agent holds it.
fn step_state(id: &str, base: WorkState, agents: &ActiveAgents) -> StepStatus {
    match agents.by_step.get(id) {
        Some(agent) if base != WorkState::Done => StepStatus {
            state: WorkState::Active,
            agent: Some(agent.agent_id.clone()),
        },
        _ => StepStatus {
            state: base,
            agent: None,
        },
    }
}

fn legacy_state(path: &str, text: &str, agents: &ActiveAgents) -> Result<PlanStateData, Error> {
    let rows = legacy::packages(text);
    let nodes: Vec<Node> = rows
        .iter()
        .map(|r| Node {
            id: r.id.clone(),
            weight: 1,
            deps: r.depends_on.clone(),
        })
        .collect();
    let pipelines = rows.iter().map(|r| (r.id.clone(), r.status)).collect();
    let steps = legacy::steps(text)
        .into_iter()
        .map(|s| {
            let base = if s.done {
                WorkState::Done
            } else {
                WorkState::Pending
            };
            let status = step_state(&s.id, base, agents);
            (s.id, status)
        })
        .collect();
    finish(path, pipelines, steps, longest_path(&nodes))
}

/// The state of the plan at `rel` with text `text`, read from `root`.
///
/// # Errors
/// `invalid_input` when the plan's own graph is refused.
pub(super) fn plan_state(
    root: &Path,
    rel: &str,
    text: &str,
    agents: &ActiveAgents,
) -> Result<PlanStateData, Error> {
    if !legacy::packages(text).is_empty() {
        return legacy_state(rel, text, agents);
    }
    if pipeline_table(text).is_none() {
        return finish(rel, BTreeMap::new(), BTreeMap::new(), Vec::new());
    }
    let g = graph(root, &root.join(rel))
        .map_err(|invalid| Error::invalid_input(messages(&invalid.errors)))?;
    let sc = scan(root, &g);
    let mut pipelines = BTreeMap::new();
    let mut steps = BTreeMap::new();
    let mut nodes = Vec::new();
    for chain in g.chains.iter().filter(|c| c.id != WAVE) {
        let Some(own) = sc.states.get(&chain.id) else {
            continue;
        };
        let blocked = !own.unmet.is_empty()
            || chain
                .depends_on
                .iter()
                .any(|d| !sc.states.get(d).is_some_and(|s| s.complete));
        let mut held = false;
        for sid in &chain.steps {
            let base = if own.merged || sc.done.contains(sid) {
                WorkState::Done
            } else if blocked {
                WorkState::Blocked
            } else {
                WorkState::Pending
            };
            let status = step_state(sid, base, agents);
            held |= status.state == WorkState::Active;
            steps.insert(sid.clone(), status);
        }
        let state = if own.failed {
            WorkState::Failed
        } else if own.merged {
            WorkState::Merged
        } else if own.complete {
            WorkState::Done
        } else if held {
            WorkState::Active
        } else if chain.status == "parked" {
            WorkState::Parked
        } else if blocked {
            WorkState::Blocked
        } else {
            WorkState::Pending
        };
        pipelines.insert(chain.id.clone(), state);
        nodes.push(Node {
            id: chain.id.clone(),
            weight: chain.steps.len(),
            deps: chain.depends_on.clone(),
        });
    }
    let critical: Vec<String> = g
        .critical_path
        .iter()
        .filter(|id| pipelines.contains_key(*id))
        .cloned()
        .collect();
    let critical = if critical.is_empty() {
        longest_path(&nodes)
    } else {
        critical
    };
    finish(rel, pipelines, steps, critical)
}

/// The pipeline whose worktree holds `cwd` in the plan at `rel`, with its
/// first step not done. `None` outside every worktree of the plan, for a
/// legacy table (it has no worktrees) and for a plan whose graph is refused.
pub(super) fn place(root: &Path, rel: &str, cwd: &Path) -> Option<(String, Option<String>)> {
    let g = graph(root, &root.join(rel)).ok()?;
    let chain = g
        .chains
        .iter()
        .filter(|c| c.id != WAVE)
        .find(|c| cwd.starts_with(&c.path))?;
    let sc = scan(root, &g);
    let step = sc
        .open
        .iter()
        .find(|(open, _)| open.id == chain.id)
        .and_then(|(_, steps)| steps.first().cloned());
    Some((chain.id.clone(), step))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, weight: usize, deps: &[&str]) -> Node {
        Node {
            id: id.to_owned(),
            weight,
            deps: deps.iter().map(|d| (*d).to_owned()).collect(),
        }
    }

    #[test]
    fn the_longest_path_follows_the_heavier_dependency() {
        let nodes = [
            node("P1", 2, &[]),
            node("P2", 1, &[]),
            node("P3", 1, &["P1", "P2"]),
        ];
        assert_eq!(longest_path(&nodes), ["P1", "P3"]);
        assert_eq!(longest_path(&[]), Vec::<String>::new());
    }

    #[test]
    fn a_dependency_cycle_ends_the_walk() {
        let nodes = [node("A", 1, &["B"]), node("B", 1, &["A"])];
        assert!(longest_path(&nodes).len() <= 2);
    }

    #[test]
    fn a_done_step_outranks_an_agent() {
        let mut agents = ActiveAgents::default();
        agents.by_step.insert(
            "S".to_owned(),
            crate::console::model::ActiveAgent {
                agent_id: "a".to_owned(),
                agent_type: "builder".to_owned(),
                tool_name: None,
            },
        );
        assert_eq!(
            step_state("S", WorkState::Done, &agents).state,
            WorkState::Done
        );
        let held = step_state("S", WorkState::Pending, &agents);
        assert_eq!(
            (held.state, held.agent.as_deref()),
            (WorkState::Active, Some("a"))
        );
    }
}
