//! `plan args`: the pipeline graph a driver schedules from (`plan.args`).

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::{Map, Value, json};

use super::external::External;
use super::parse::{CRIT_RE, ID_RE, Parsed, Row, clean, file_tokens, indent_of, read, resolve};
use crate::py::{py_strip, re, rel};
use crate::report::Level;
use crate::worktree::names::{plan_slug, resolve_feature};

static STEP_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\s*)- \[([ xX])\] \*\*Step ([^*:\s]+):?\*\*:?\s*(.*)$"));
static SUB_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s+[-*]\s+(Files|Covers):\s*(.*)$"));
static PATH_RE: LazyLock<Regex> = LazyLock::new(|| re(r"`[^`\s]*[/.][^`\s]*`"));
static ITEM_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(\s*)- \[[ xX]\] "));
static BULLET_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[-*]\s"));
static HEAD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(#{1,6})\s+(.*)$"));
static WAVE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^Contract wave\b"));
static FENCE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(```|~~~)"));
static ARROW_RE: LazyLock<Regex> = LazyLock::new(|| re(r"→|->"));
/// `before P1.2`, or a list that ends in `and`: `before P1.1, P1.2 and P1.4`.
static BEFORE_RE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\bbefore\s+(?:steps?\s+)?(`?[\w\-]+(?:\.[\w\-]+)*`?(?:(?:\s*,\s*`?[\w\-]+(?:\.[\w\-]+)*`?)*,?\s+and\s+`?[\w\-]+(?:\.[\w\-]+)*`?)?)",
    )
});
static STEP_ID_RE: LazyLock<Regex> = LazyLock::new(|| re(r"[\w\-]+(?:\.[\w\-]+)*"));
static CRIT_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^[\w.\-]+"));

/// One step of a plan, or the synthetic step of a pipeline without step lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    /// The pipeline the step belongs to; `None` when no pipeline id prefixes it.
    pub(crate) pipeline: Option<String>,
    /// The text after `**Step ID:**`; the pipeline's Scope for a synthetic step.
    pub(crate) title: String,
    /// The paths of the `- Files:` sub-bullets.
    pub(crate) files: Vec<String>,
    /// The IDs of the `- Covers:` sub-bullets.
    pub(crate) covers: Vec<String>,
    /// True for `- [x]`.
    pub(crate) done: bool,
    /// 1-based line.
    pub(crate) line: usize,
    synthetic: bool,
}

impl Serialize for Step {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(6))?;
        map.serialize_entry("pipeline", &self.pipeline)?;
        map.serialize_entry("title", &self.title)?;
        map.serialize_entry("files", &self.files)?;
        // Python builds a synthetic step with `done` before `covers`.
        if self.synthetic {
            map.serialize_entry("done", &self.done)?;
            map.serialize_entry("covers", &self.covers)?;
        } else {
            map.serialize_entry("covers", &self.covers)?;
            map.serialize_entry("done", &self.done)?;
        }
        map.serialize_entry("line", &self.line)?;
        map.end()
    }
}

/// Steps by id, in first-seen order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Steps(pub(crate) Vec<(String, Step)>);

impl Serialize for Steps {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (id, step) in &self.0 {
            map.serialize_entry(id, step)?;
        }
        map.end()
    }
}

/// One pipeline of the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct GraphPipeline {
    pub(crate) id: String,
    pub(crate) repo: String,
    pub(crate) scope: String,
    pub(crate) files: Vec<String>,
    pub(crate) depends_on: Vec<String>,
    /// `<plan-slug>/<pipeline id>` dependencies on other plans.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) external: Vec<String>,
    pub(crate) marks: Vec<String>,
    pub(crate) status: String,
    pub(crate) wave: usize,
    pub(crate) steps: Vec<String>,
}

/// The graph of a valid plan; field order is the JSON key order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Graph {
    ok: bool,
    command: &'static str,
    pub(crate) plan: String,
    pub(crate) state: Option<String>,
    pub(crate) federated: bool,
    pub(crate) pipelines: Vec<GraphPipeline>,
    pub(crate) steps: Steps,
    /// Per pipeline, its step ids in order: serial inside.
    pub(crate) chains: Vec<Vec<String>>,
    /// `[dependency, dependent]`: parallel across.
    pub(crate) edges: Vec<[String; 2]>,
    pub(crate) waves: Vec<Vec<String>>,
    pub(crate) critical_path: Vec<String>,
    /// Pending pipelines whose dependencies are all merged or met, critical path first.
    pub(crate) ready: Vec<String>,
}

/// A plan that has no graph: the `ok: false` answer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Invalid {
    pub(crate) plan: String,
    /// `{check, path, line, message}` objects.
    pub(crate) errors: Vec<Value>,
}

impl Invalid {
    /// The envelope `{ok: false, command, plan, errors}`.
    #[must_use]
    pub(crate) fn to_map(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("ok".to_owned(), Value::Bool(false));
        map.insert("command".to_owned(), Value::from("plan args"));
        map.insert("plan".to_owned(), Value::from(self.plan.as_str()));
        map.insert("errors".to_owned(), Value::Array(self.errors.clone()));
        map
    }
}

impl Graph {
    /// The envelope as a JSON object.
    #[must_use]
    pub(crate) fn to_map(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    }
}

fn finding(check: &str, path: &str, line: Option<usize>, message: &str) -> Value {
    json!({"check": check, "path": path, "line": line, "message": message})
}

/// The pipeline a step id belongs to: the id itself, else the longest pipeline id before a `.`.
fn step_pipeline(sid: &str, ids: &[&str]) -> Option<String> {
    if ids.contains(&sid) {
        return Some(sid.to_owned());
    }
    ids.iter()
        .filter(|pid| sid.strip_prefix(**pid).is_some_and(|r| r.starts_with('.')))
        .max_by_key(|pid| pid.chars().count())
        .map(|pid| (*pid).to_owned())
}

/// The `Files:` and `Covers:` texts of the checklist item on line index `at`. A bullet may wrap:
/// its deeper-indented lines up to a blank line or the next bullet belong to it. A line after one that
/// does not end in a comma may be prose, so only its backticked paths count.
fn sub_bullets(lines: &[String], at: usize, indent: usize) -> (Vec<String>, Vec<String>) {
    let (mut files, mut covers) = (Vec::new(), Vec::new());
    let mut open: Option<(bool, usize)> = None;
    for ln in lines.iter().skip(at + 1) {
        let blank = py_strip(ln).is_empty();
        if !blank && indent_of(ln) <= indent {
            break;
        }
        let text = if let Some(sub) = SUB_RE.captures(ln) {
            let is_files = sub.get(1).is_some_and(|g| g.as_str() == "Files");
            open = Some((is_files, indent_of(ln)));
            sub.get(2).map_or("", |g| g.as_str()).to_owned()
        } else if !blank
            && !BULLET_RE.is_match(ln)
            && open.is_some_and(|(_, own)| indent_of(ln) > own)
        {
            let listed = |list: &[String]| list.last().is_none_or(|l| py_strip(l).ends_with(','));
            let more = py_strip(ln);
            match open {
                Some((true, _)) if !listed(&files) => PATH_RE
                    .find_iter(more)
                    .map(|path| path.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => more.to_owned(),
            }
        } else {
            open = None;
            continue;
        };
        match open {
            Some((true, _)) => files.push(text),
            _ => covers.push(text),
        }
    }
    (files, covers)
}

/// The text of the step on line index `at`: its line and the deeper-indented ones, code fences left
/// out, joined by one space.
fn step_body(lines: &[String], at: usize, indent: usize) -> String {
    let mut fence = false;
    let mut body = Vec::new();
    for (i, ln) in lines.iter().enumerate().skip(at) {
        if FENCE_RE.is_match(ln) {
            fence = !fence;
        } else if !fence && !py_strip(ln).is_empty() {
            if i > at && indent_of(ln) <= indent {
                break;
            }
            body.push(py_strip(ln));
        }
    }
    body.join(" ")
}

/// What is wrong with the checklist of `plan`: a pipeline's step under the contract wave, which the
/// scheduler would run in both, a step that says it runs before one above it, and a listed file that
/// is no path, which no commit can match.
pub(super) fn check_steps(root: &Path, plan: &Parsed) -> Vec<(Level, &'static str, usize, String)> {
    let ids: Vec<&str> = plan.rows.iter().map(|r| r.id.as_str()).collect();
    let mut found = Vec::new();
    let (mut fence, mut wave) = (false, None);
    // The step ids seen so far with their pipelines: what stands above the current line.
    let mut above: Vec<(&str, String)> = Vec::new();
    for (i, ln) in plan.lines.iter().enumerate() {
        if FENCE_RE.is_match(ln) {
            fence = !fence;
        }
        if fence {
            continue;
        }
        if let Some(head) = HEAD_RE.captures(ln) {
            let level = head.get(1).map_or(0, |g| g.as_str().len());
            if WAVE_RE.is_match(head.get(2).map_or("", |g| g.as_str())) {
                wave = Some(level);
            } else if wave.is_some_and(|own| level <= own) {
                wave = None;
            }
        }
        let Some(item) = ITEM_RE.captures(ln) else {
            continue;
        };
        if wave.is_some()
            && let Some(m) = STEP_RE.captures(ln)
            && let sid = m.get(3).map_or("", |g| g.as_str())
            && let Some(pipeline) = step_pipeline(sid, &ids)
        {
            let message = format!(
                "step {sid} is under the contract wave and in pipeline {pipeline}, so it would run twice: move it to the pipeline steps, or drop the row"
            );
            found.push((Level::Error, "plan-wave", i + 1, message));
        }
        let indent = item.get(1).map_or(0, |g| g.as_str().chars().count());
        if let Some(m) = STEP_RE.captures(ln)
            && let sid = m.get(3).map_or("", |g| g.as_str())
            && let Some(pipeline) = step_pipeline(sid, &ids)
        {
            let body = step_body(&plan.lines, i, indent);
            for list in BEFORE_RE.captures_iter(&body).filter_map(|c| c.get(1)) {
                for target in STEP_ID_RE.find_iter(list.as_str()).map(|t| t.as_str()) {
                    if above
                        .iter()
                        .any(|(id, own)| *id == target && *own == pipeline)
                    {
                        let message = format!(
                            "step {sid} says it runs before {target}, which stands above it: move the step"
                        );
                        found.push((Level::Warning, "plan-order", i + 1, message));
                    }
                }
            }
            above.push((sid, pipeline));
        }
        // A federated plan lists files of other repositories, so the root says nothing about them.
        if plan.federated {
            continue;
        }
        for name in file_tokens(&sub_bullets(&plan.lines, i, indent).0.join(", ")) {
            if !name.contains('/') && !root.join(&name).exists() {
                let message = format!(
                    "`{name}` in a Files list is no file at the repository root: write its path from the root, unless the step creates it there"
                );
                found.push((Level::Warning, "plan-files", i + 1, message));
            }
        }
    }
    found
}

fn read_steps(plan: &Parsed, ids: &[&str]) -> Steps {
    let mut steps: Vec<(String, Step)> = Vec::new();
    for (i, ln) in plan.lines.iter().enumerate() {
        let Some(m) = STEP_RE.captures(ln) else {
            continue;
        };
        let sid = m.get(3).map_or("", |g| g.as_str());
        if steps.iter().any(|(id, _)| id == sid) {
            continue;
        }
        let indent = m.get(1).map_or(0, |g| g.as_str().chars().count());
        let (files, covers) = sub_bullets(&plan.lines, i, indent);
        let step = Step {
            pipeline: step_pipeline(sid, ids),
            title: py_strip(m.get(4).map_or("", |g| g.as_str())).to_owned(),
            files: file_tokens(&files.join(", ")),
            covers: ID_RE
                .find_iter(&covers.join(" "))
                .map(|f| f.as_str().to_owned())
                .collect(),
            done: m.get(2).is_some_and(|g| g.as_str() != " "),
            line: i + 1,
            synthetic: false,
        };
        steps.push((sid.to_owned(), step));
    }
    Steps(steps)
}

/// The pipeline ids of the first `**Critical path:**` line, in order.
fn critical(plan: &Parsed) -> Vec<String> {
    let Some(caps) = plan.lines.iter().find_map(|ln| CRIT_RE.captures(ln)) else {
        return Vec::new();
    };
    let rest = caps.get(1).map_or("", |g| g.as_str());
    ARROW_RE
        .split(rest)
        .filter_map(|seg| {
            let seg = clean(seg);
            let seg = seg.trim_matches(['[', ']', '(', ')', ' ']);
            let tok = CRIT_TOKEN_RE.find(seg)?.as_str();
            plan.index(tok).map(|_| tok.to_owned())
        })
        .collect()
}

/// The one step of a pipeline that has no step lines.
fn synthetic_step(r: &Row) -> Step {
    Step {
        pipeline: Some(r.id.clone()),
        title: r.scope.clone(),
        files: r.files.clone(),
        covers: ID_RE
            .find_iter(&r.scope)
            .map(|f| f.as_str().to_owned())
            .collect(),
        done: r.status == "merged",
        line: r.line,
        synthetic: true,
    }
}

/// Pending pipelines whose dependencies are all merged, critical path first.
fn ready_set(plan: &Parsed, crit: &[String]) -> Vec<String> {
    let merged = |id: &str| plan.row(id).is_some_and(|r| r.status == "merged");
    let mut ready: Vec<String> = plan
        .rows
        .iter()
        .enumerate()
        .filter(|(idx, r)| r.status == "pending" && plan.deps(*idx).into_iter().all(merged))
        .map(|(_, r)| r.id.clone())
        .collect();
    // Stable: pipelines off the critical path keep table order.
    ready.sort_by_key(|pid| match crit.iter().position(|c| c == pid) {
        Some(at) => (false, at),
        None => (true, 0),
    });
    ready
}

/// The graph of the plan at `path` (`plan.args`): a relative path is tried
/// against `root` first, then the working directory. `ready` leaves out a
/// pipeline with an unmet external dependency.
///
/// # Errors
/// [`Invalid`] when the file is missing, has no pipeline table, names an
/// unknown dependency, repeats a pipeline id or holds a dependency cycle.
pub(crate) fn args(root: &Path, path: &Path) -> Result<Graph, Invalid> {
    let mut graph = read_graph(root, path)?;
    if graph.pipelines.iter().any(|p| !p.external.is_empty()) {
        let file = resolve(root, path);
        let feature = resolve_feature(root, &plan_slug(&file), &read(&file)).name;
        let mut external = External::new(root, &file, &feature);
        graph.ready.retain(|id| {
            let pipeline = graph.pipelines.iter().find(|p| p.id == *id);
            pipeline.is_none_or(|p| external.unmet(&p.external).is_empty())
        });
    }
    Ok(graph)
}

/// [`args`] without a look at other plans: `ready` counts local dependencies only.
///
/// # Errors
/// As [`args`].
pub(crate) fn read_graph(root: &Path, path: &Path) -> Result<Graph, Invalid> {
    let file = resolve(root, path);
    let shown = rel(root, &file);
    if !file.is_file() {
        return Err(Invalid {
            errors: vec![finding("plan-state", &shown, None, "plan file not found")],
            plan: shown,
        });
    }
    let plan = Parsed::new(root, &file);
    let mut errors: Vec<Value> = plan
        .findings
        .iter()
        .filter(|f| f.level == Level::Error && ["plan-deps", "plan-cycle"].contains(&f.check))
        .map(|f| finding(f.check, &plan.rel, f.line, &f.message))
        .collect();
    if plan.table.is_none() || !plan.column("Pipeline") {
        errors.insert(
            0,
            finding("plan-columns", &plan.rel, None, "no pipeline table"),
        );
    }
    if !errors.is_empty() {
        return Err(Invalid {
            plan: shown,
            errors,
        });
    }
    let ids: Vec<&str> = plan.rows.iter().map(|r| r.id.as_str()).collect();
    let mut steps = read_steps(&plan, &ids);
    let computed = plan.waves();
    let (mut chains, mut pipelines, mut edges) = (Vec::new(), Vec::new(), Vec::new());
    let mut waves: Vec<(usize, Vec<String>)> = Vec::new();
    for (idx, r) in plan.rows.iter().enumerate() {
        let mut own: Vec<String> = steps
            .0
            .iter()
            .filter(|(_, s)| s.pipeline.as_deref() == Some(r.id.as_str()))
            .map(|(sid, _)| sid.clone())
            .collect();
        if own.is_empty() {
            steps.0.push((r.id.clone(), synthetic_step(r)));
            own.push(r.id.clone());
        }
        let wave = computed.get(idx).copied().unwrap_or(1);
        match waves.iter_mut().find(|(w, _)| *w == wave) {
            Some((_, members)) => members.push(r.id.clone()),
            None => waves.push((wave, vec![r.id.clone()])),
        }
        let deps: Vec<String> = plan.deps(idx).into_iter().map(str::to_owned).collect();
        edges.extend(deps.iter().map(|d| [d.clone(), r.id.clone()]));
        chains.push(own.clone());
        pipelines.push(GraphPipeline {
            id: r.id.clone(),
            repo: r.repo.clone(),
            scope: r.scope.clone(),
            files: r.files.clone(),
            depends_on: deps,
            external: r.external.clone(),
            marks: r.marks.clone(),
            status: r.status.clone(),
            wave,
            steps: own,
        });
    }
    waves.sort_by_key(|(w, _)| *w);
    let crit = critical(&plan);
    let ready = ready_set(&plan, &crit);
    Ok(Graph {
        ok: true,
        command: "plan args",
        plan: shown,
        state: plan.status.state.clone(),
        federated: plan.federated,
        pipelines,
        steps,
        chains,
        edges,
        waves: waves.into_iter().map(|(_, members)| members).collect(),
        critical_path: crit,
        ready,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "# Plan: t\n\n## Status\n\n- State:   executing\n\n\
| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|\n\
| P1 | C-001 | `a/` | 1 | — | | merged |\n\
| P2 | C-002, S-9 | `b.rs` | 2 | P1 | | pending |\n\
| P3 | C-003 | `c.rs` | 2 | P1 | | pending |\n\
| P4 | C-004 | `d.rs` | 3 | P2, P3 | | pending |\n\n\
**Critical path:** P1 → P3 → P4\n\n\
- [x] **Step P1.1:** first\n  - Files: `a/x.rs`\n  - Covers: C-001\n\
- [ ] **Step P2:** second\n  - Covers: C-002, S-009\n";

    fn plan_at(text: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("p.md");
        std::fs::write(&file, text).expect("write");
        (dir, file)
    }

    #[test]
    fn args_orders_waves_ready_and_critical_path() {
        let (dir, file) = plan_at(PLAN);
        let g = args(dir.path(), &file).expect("valid graph");
        assert_eq!(g.waves, [vec!["P1"], vec!["P2", "P3"], vec!["P4"]]);
        assert_eq!(g.edges.len(), 4);
        assert_eq!(g.critical_path, ["P1", "P3", "P4"]);
        assert_eq!(
            g.ready,
            ["P3", "P2"],
            "critical path first, then table order"
        );
        assert_eq!(g.state.as_deref(), Some("executing"));
        assert!(!g.federated);
    }

    #[test]
    fn args_steps_chain_per_pipeline_with_synthetic_fallback() {
        let (dir, file) = plan_at(PLAN);
        let g = args(dir.path(), &file).expect("valid graph");
        assert_eq!(g.chains, [vec!["P1.1"], vec!["P2"], vec!["P3"], vec!["P4"]]);
        let step = |id: &str| {
            g.steps
                .0
                .iter()
                .find(|(k, _)| k == id)
                .map(|(_, s)| s.clone())
        };
        let first = step("P1.1").expect("P1.1");
        assert_eq!(first.pipeline.as_deref(), Some("P1"));
        assert_eq!(
            (first.done, first.files, first.covers),
            (true, vec!["a/x.rs".to_owned()], vec!["C-001".to_owned()])
        );
        assert_eq!(step("P2").expect("P2").covers, ["C-002", "S-009"]);
        let synthetic = step("P3").expect("synthetic");
        assert_eq!((synthetic.title.as_str(), synthetic.line), ("C-003", 11));
        let keys: Vec<String> = g.to_map()["steps"]["P3"]
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            keys,
            ["pipeline", "title", "files", "done", "covers", "line"]
        );
    }

    #[test]
    fn a_wrapped_files_or_covers_bullet_is_read_whole() {
        let text = "- State: executing\n\n| Pipeline | Scope | Expected Files | Depends on |\n|---|---|---|---|\n| P1 | C-1 | `a/` | |\n\n- [ ] **Step P1.1:** One\n  - Files: `a/b.rs`,\n    `a/c.rs`\n  - Details: not `a/x.rs`\n    nor `a/y.rs`\n  - Covers: C-001,\n    C-002\n\n    `a/z.rs` is prose after a blank line.\n- [ ] **Step P1.2:** Two\n  - Files: `a/d.rs` and\n    `a/e.rs`, to hold\n    the `Widget` type\n";
        let (dir, file) = plan_at(text);
        let steps = args(dir.path(), &file).expect("graph").steps.0;
        let one = &steps.first().expect("a step").1;
        assert_eq!(one.files, ["a/b.rs", "a/c.rs"]);
        assert_eq!(one.covers, ["C-001", "C-002"]);
        assert_eq!(steps.get(1).expect("two").1.files, ["a/d.rs", "a/e.rs"]);
    }

    #[test]
    fn args_refuses_a_cycle_an_unknown_dependency_and_a_missing_file() {
        let cyc = PLAN.replace(
            "| P1 | C-001 | `a/` | 1 | — |",
            "| P1 | C-001 | `a/` | 1 | P4 |",
        );
        let (dir, file) = plan_at(&cyc);
        let err = args(dir.path(), &file).expect_err("cycle");
        assert_eq!(err.errors[0]["check"], "plan-cycle");
        assert_eq!(
            err.errors[0]["message"],
            "dependency cycle: P1 -> P4 -> P2 -> P1"
        );
        let unknown = PLAN.replace("| P1 |  ", "x").replace("P2, P3", "P2, P9");
        let (dir, file) = plan_at(&unknown);
        let err = args(dir.path(), &file).expect_err("unknown");
        assert_eq!(err.errors[0]["check"], "plan-deps");
        let err = args(dir.path(), Path::new("nope.md")).expect_err("missing");
        assert_eq!(err.errors[0]["message"], "plan file not found");
        let (dir, file) = plan_at("# no table\n");
        let err = args(dir.path(), &file).expect_err("no table");
        assert_eq!(err.errors[0]["check"], "plan-columns");
    }

    #[test]
    fn step_pipeline_takes_the_longest_dotted_prefix() {
        assert_eq!(step_pipeline("P1", &["P1", "P1.1"]).as_deref(), Some("P1"));
        assert_eq!(
            step_pipeline("P1.2.3", &["P1", "P1.2"]).as_deref(),
            Some("P1.2")
        );
        assert_eq!(step_pipeline("P10.1", &["P1"]), None);
    }
}
