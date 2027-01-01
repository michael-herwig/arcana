//! `hex next` and `hex next --driver`: what is ready now, and the driver's args object.

use std::collections::HashSet;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::scan::{Scan, brief_command, chain_class, peak, scan};
use crate::agents;
use crate::config::resolve;
use crate::invocation;
use crate::queue::ledger::{self, HeldStep};
use crate::queue::store;
use crate::report::Refusal;
use crate::rundir;
use crate::width::{Costs, Kind, width};
use crate::worktree::graph::{Chain, Graph, Invalid, graph};
use crate::worktree::names::WAVE;

fn strings(items: &[String]) -> Value {
    Value::Array(items.iter().map(|s| Value::from(s.as_str())).collect())
}

fn graph_failure(command: &str, invalid: &Invalid) -> Map<String, Value> {
    let mut res = Map::new();
    res.insert("ok".to_owned(), false.into());
    res.insert("command".to_owned(), command.into());
    res.insert("errors".to_owned(), Value::Array(invalid.errors.clone()));
    res
}

fn stranded(sc: &Scan<'_>) -> Value {
    Value::Array(
        sc.stranded
            .iter()
            .map(|s| json!({"id": s.id, "blocked_by": s.blocked_by}))
            .collect(),
    )
}

/// `[{id, on, why}]`: the chains that wait on another plan.
fn waiting(sc: &Scan<'_>) -> Value {
    sc.waiting
        .iter()
        .map(|w| {
            let (on, why): (Vec<&str>, Vec<&str>) =
                w.on.iter()
                    .map(|(token, why)| (token.as_str(), why.as_str()))
                    .unzip();
            json!({"id": w.id, "on": on, "why": why})
        })
        .collect()
}

fn is_waiting(sc: &Scan<'_>, id: &str) -> bool {
    sc.waiting.iter().any(|w| w.id == id)
}

fn build_width(root: &Path, items: usize, share: Option<u64>) -> Map<String, Value> {
    let items = i64::try_from(items).unwrap_or(i64::MAX);
    width(
        root,
        Kind::Build,
        Some(items),
        None,
        None,
        None,
        Costs {
            share,
            ..Costs::default()
        },
    )
}

/// The steps of plan `slug` the queue withholds and the run has not finished.
/// Empty without queue records; an error when the queue does not read.
fn held_steps(root: &Path, slug: &str, done: &HashSet<String>) -> Result<Vec<HeldStep>, Refusal> {
    let Ok(common_dir) = rundir::common_dir(root) else {
        return Ok(Vec::new());
    };
    match store::read_queue(&common_dir) {
        Ok(Some(queue)) if !queue.records.is_empty() => {}
        Ok(_) => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let held = ledger::withheld(root)?;
    Ok(held
        .steps
        .into_iter()
        .filter(|h| step_of(&h.step, slug).is_some_and(|s| !done.contains(s)))
        .collect())
}

/// `step` of a `<plan-slug>/<step id>` held in plan `slug`.
fn step_of<'a>(held: &'a str, slug: &str) -> Option<&'a str> {
    held.strip_prefix(slug)?.strip_prefix('/')
}

fn is_held(held: &[HeldStep], slug: &str, step: &str) -> bool {
    held.iter().any(|h| step_of(&h.step, slug) == Some(step))
}

fn parked(held: &[HeldStep]) -> Value {
    Value::Array(
        held.iter()
            .map(|h| json!({"step": h.step, "decision": h.decision}))
            .collect(),
    )
}

/// The commits that name an open step but no plan, newest first.
fn unscoped(sc: &Scan<'_>) -> Value {
    let items = sc.unscoped.iter();
    items
        .map(|(step, sha)| json!({"step": step, "sha": sha}))
        .collect()
}

/// `{ok: false, command, error, fix}`: the queue cannot say what it withholds, so no step is released.
fn queue_failure(command: &str, why: &Refusal) -> Map<String, Value> {
    let mut res = Map::new();
    res.insert("ok".to_owned(), false.into());
    res.insert("command".to_owned(), command.into());
    res.insert(
        "error".to_owned(),
        format!("the decision queue does not read: {}", why.error).into(),
    );
    res.insert("fix".to_owned(), why.fix.as_str().into());
    res
}

fn width_of(w: &Map<String, Value>) -> usize {
    w.get("width")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}

/// The first open step of every ready chain, cut to the build width (`brief.next_batch`).
pub(super) fn next_batch(root: &Path, plan: &str, share: Option<u64>) -> Map<String, Value> {
    let g = match graph(root, Path::new(plan)) {
        Ok(g) => g,
        Err(invalid) => return graph_failure("next", &invalid),
    };
    let sc = scan(root, &g);
    let held = match held_steps(root, &g.slug, &sc.done) {
        Ok(held) => held,
        Err(why) => return queue_failure("next", &why),
    };
    let ready: Vec<&(&Chain, String)> = sc
        .ready
        .iter()
        .filter(|(_, sid)| !is_held(&held, &g.slug, sid))
        .collect();
    let w = build_width(root, ready.len(), share);
    let classes = resolve(root).classes();
    let agent = agents::agent_type(root, "builder");
    let mut batch = Vec::new();
    for (c, sid) in ready.into_iter().take(width_of(&w)) {
        let cls = chain_class(c);
        let class = classes.iter().find(|k| k.name == cls);
        batch.push(json!({
            "id": sid,
            "pipeline": c.id,
            "class": cls,
            "model": class.and_then(|k| k.model.clone()),
            "effort": class.map(|k| k.effort.clone()),
            "agent": agent,
            "first": c.steps.first() == Some(sid),
            "brief": brief_command(root, &g.plan, sid),
        }));
    }
    let state = if !batch.is_empty() {
        "ready"
    } else if !sc.complete.is_empty() {
        "merge"
    } else if !sc.waiting.is_empty()
        && sc.stranded.is_empty()
        && sc.open.iter().all(|(c, _)| is_waiting(&sc, &c.id))
    {
        "waiting"
    } else if !sc.stranded.is_empty() || sc.remaining != 0 {
        "stranded"
    } else if !g.chains.is_empty() && sc.merged.len() == g.chains.len() {
        "merged"
    } else if g.chains.is_empty() {
        "empty"
    } else {
        "stranded"
    };
    let mut res = Map::new();
    res.insert("ok".to_owned(), true.into());
    res.insert("command".to_owned(), "next".into());
    res.insert("plan".to_owned(), g.plan.as_str().into());
    res.insert("state".to_owned(), state.into());
    res.insert("batch".to_owned(), Value::Array(batch));
    res.insert("width".to_owned(), Value::Object(w));
    res.insert("complete".to_owned(), strings(&sc.complete));
    res.insert("merged".to_owned(), strings(&sc.merged));
    res.insert("failed".to_owned(), strings(&sc.failed));
    res.insert("stranded".to_owned(), stranded(&sc));
    res.insert("remaining".to_owned(), sc.remaining.into());
    if !sc.waiting.is_empty() {
        res.insert("waiting".to_owned(), waiting(&sc));
    }
    if !held.is_empty() {
        res.insert("parked".to_owned(), parked(&held));
    }
    if !sc.unscoped.is_empty() {
        res.insert("unscoped".to_owned(), unscoped(&sc));
    }
    res
}

/// Every open chain with the steps the queue does not withhold; a chain with
/// none left drops out.
fn open_chains<'a>(sc: &Scan<'a>, held: &[HeldStep], slug: &str) -> Vec<(&'a Chain, Vec<String>)> {
    sc.open
        .iter()
        .filter_map(|(c, remaining)| {
            let kept: Vec<String> = remaining
                .iter()
                .filter(|s| !is_held(held, slug, s))
                .cloned()
                .collect();
            (!kept.is_empty()).then_some((*c, kept))
        })
        .collect()
}

fn driver_chains(sc: &Scan<'_>, open: &[(&Chain, Vec<String>)]) -> Vec<Value> {
    open.iter()
        .map(|(c, remaining)| {
            let after: Vec<&String> = c
                .depends_on
                .iter()
                .filter(|d| !sc.states.get(*d).is_some_and(|s| s.complete))
                .collect();
            json!({"id": c.id, "steps": remaining, "class": chain_class(c), "after": after})
        })
        .collect()
}

/// The hex-drive args object (`brief.driver_args`).
pub(super) fn driver_args(root: &Path, plan: &str, share: Option<u64>) -> Map<String, Value> {
    let g: Graph = match graph(root, Path::new(plan)) {
        Ok(g) => g,
        Err(invalid) => return graph_failure("next --driver", &invalid),
    };
    let sc = scan(root, &g);
    let held = match held_steps(root, &g.slug, &sc.done) {
        Ok(held) => held,
        Err(why) => return queue_failure("next --driver", &why),
    };
    // The driver reads an id outside its list as complete: `waiting` already holds every chain
    // behind a waiting one, and all of them stay out.
    let mut open = open_chains(&sc, &held, &g.slug);
    open.retain(|(c, _)| !is_waiting(&sc, &c.id));
    let chains = driver_chains(&sc, &open);
    let after: Vec<Vec<String>> = chains
        .iter()
        .map(|c| {
            c.get("after")
                .and_then(Value::as_array)
                .map_or_default(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
        })
        .collect();
    let nodes: Vec<(&str, &[String])> = open
        .iter()
        .zip(&after)
        .map(|((c, _), a)| (c.id.as_str(), a.as_slice()))
        .collect();
    let w = build_width(root, peak(&nodes), share);
    let mut classes = Map::new();
    for k in resolve(root).classes() {
        classes.insert(
            k.name.to_owned(),
            json!({"model": k.model, "effort": k.effort}),
        );
    }
    let mut briefs = Map::new();
    for (_, remaining) in &open {
        for s in remaining {
            briefs.insert(s.clone(), brief_command(root, &g.plan, s).into());
        }
    }
    let mut res = Map::new();
    res.insert("ok".to_owned(), true.into());
    res.insert("command".to_owned(), "next --driver".into());
    res.insert("plan".to_owned(), g.plan.as_str().into());
    res.insert("root".to_owned(), root.to_string_lossy().as_ref().into());
    res.insert("spine".to_owned(), invocation::prefix().into());
    res.insert(
        "width".to_owned(),
        w.get("width").cloned().unwrap_or(Value::Null),
    );
    res.insert(
        "bound_by".to_owned(),
        w.get("bound_by").cloned().unwrap_or_else(|| json!([])),
    );
    res.insert("classes".to_owned(), Value::Object(classes));
    res.insert(
        "agent".to_owned(),
        agents::agent_type(root, "builder").into(),
    );
    res.insert("chains".to_owned(), Value::Array(chains));
    res.insert("stranded".to_owned(), stranded(&sc));
    res.insert("briefs".to_owned(), Value::Object(briefs));
    if !sc.waiting.is_empty() {
        res.insert("waiting".to_owned(), waiting(&sc));
    }
    if !held.is_empty() {
        res.insert("parked".to_owned(), parked(&held));
    }
    if !sc.unscoped.is_empty() {
        res.insert("unscoped".to_owned(), unscoped(&sc));
    }
    res
}

/// The text lines of a `next` answer.
pub(super) fn next_lines(res: &Map<String, Value>) -> Vec<String> {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let list = |v: &Value| -> Vec<String> {
        v.as_array().map_or_default(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
    };
    let get = |k: &str| res.get(k).cloned().unwrap_or(Value::Null);
    let mut lines = vec![format!(
        "state: {} ({} steps left)",
        get("state").as_str().unwrap_or(""),
        get("remaining").as_u64().unwrap_or(0)
    )];
    for b in get("batch").as_array().into_iter().flatten() {
        let model = b
            .get("model")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .unwrap_or("session model");
        let agent = b
            .get("agent")
            .and_then(Value::as_str)
            .filter(|a| !a.is_empty());
        lines.push(format!(
            "  {}  {}  {}  {} @{}{}{}",
            text(b, "id"),
            text(b, "pipeline"),
            text(b, "class"),
            model,
            text(b, "effort"),
            agent.map_or_else(String::new, |a| format!(" as {a}")),
            if b.get("first") == Some(&Value::Bool(true)) {
                "  (first step: brief prepares the worktree)"
            } else {
                ""
            }
        ));
    }
    let w = get("width");
    let bound = list(w.get("bound_by").unwrap_or(&Value::Null));
    lines.push(format!(
        "width: {} (bound by {})",
        w.get("width").and_then(Value::as_u64).unwrap_or(0),
        if bound.is_empty() {
            "-".to_owned()
        } else {
            bound.join(", ")
        }
    ));
    for k in ["complete", "merged", "failed"] {
        let items = list(&get(k));
        if !items.is_empty() {
            lines.push(format!("{k}: {}", items.join(", ")));
        }
    }
    for s in get("stranded").as_array().into_iter().flatten() {
        lines.push(format!(
            "stranded: {} (blocked by {})",
            text(s, "id"),
            list(s.get("blocked_by").unwrap_or(&Value::Null)).join(", ")
        ));
    }
    for w in get("waiting").as_array().into_iter().flatten() {
        let null = Value::Null;
        let on = list(w.get("on").unwrap_or(&null));
        let why = list(w.get("why").unwrap_or(&null));
        let held: Vec<String> = on
            .iter()
            .zip(&why)
            .map(|(token, why)| format!("{token}: {why}"))
            .collect();
        lines.push(format!(
            "waiting: {} (on {})",
            text(w, "id"),
            held.join("; ")
        ));
    }
    for p in get("parked").as_array().into_iter().flatten() {
        lines.push(format!(
            "parked: {} (decision {})",
            text(p, "step"),
            text(p, "decision")
        ));
    }
    for u in get("unscoped").as_array().into_iter().flatten() {
        let sha: String = text(u, "sha").chars().take(10).collect();
        let step = text(u, "step");
        let boxes = if step == WAVE {
            "every box of the contract wave".to_owned()
        } else {
            format!("the box of {step}")
        };
        lines.push(format!(
            "not counted: {step} ({sha}): the commit names no plan; tick {boxes} in the plan if it is this plan's work"
        ));
    }
    lines
}

/// Python's `json.dumps(value)`: `", "` and `": "` separators, non-ASCII as `\uXXXX`.
pub(super) fn dumps(value: &Value) -> String {
    crate::py::json_dumps(value, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dumps_matches_python_separators_and_escapes() {
        let v = json!({"a": [1, "é", null], "b": true});
        assert_eq!(dumps(&v), r#"{"a": [1, "\u00e9", null], "b": true}"#);
    }

    #[test]
    fn dumps_escapes_del_and_prints_floats_like_python() {
        let v = json!({"s": "\u{7f}", "f": [1.0, 1e-7, 1e22, 3]});
        assert_eq!(dumps(&v), r#"{"s": "\u007f", "f": [1.0, 1e-07, 1e+22, 3]}"#);
    }
}
