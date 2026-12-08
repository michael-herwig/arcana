//! The worktree graph of a plan: the contract-wave chain, the pipeline chains,
//! derived progress (`done_steps`, `chain_state`) (`hexlib/worktree.py`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::cmd::{head, is_anc, real, registered, rev, step_trailers};
use super::names::{
    FeatureSource, WAVE, abspath, pipeline_branch, pipeline_slug, plan_slug, resolve_feature,
    worktree_path,
};
use crate::plan::graph::args;
use crate::plan::parse::{ID_RE, file_tokens, read, resolve};
use crate::py::{is_py_space, py_strip, re, rel, repr, splitlines};

static WAVE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(#{2,6})\s+Contract wave\b"));
static HEAD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(#{1,6})\s"));
static ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\s*)- \[([ xX])\] \*\*(.+?)\*\*\s*(.*)$"));
static SUB_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(\s+)[-*]\s+(Files|Covers):\s*(.*)$"));
static BULLET_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[-*]\s"));
static CHECK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\s*Check:\s*(.*)$"));
static FENCE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(```|~~~)"));
static TICK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"`([^`]+)`"));

/// One step of the graph (the contract wave is the step `wave`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WStep {
    pub(crate) pipeline: Option<String>,
    pub(crate) title: String,
    pub(crate) files: Vec<String>,
    pub(crate) covers: Vec<String>,
    pub(crate) done: bool,
    pub(crate) line: usize,
}

/// One chain: the contract wave or a pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chain {
    pub(crate) id: String,
    pub(crate) slug: String,
    pub(crate) branch: String,
    pub(crate) path: PathBuf,
    pub(crate) steps: Vec<String>,
    pub(crate) depends_on: Vec<String>,
    /// The declared file set: Expected Files, then every own step's Files.
    pub(crate) files: Vec<String>,
    pub(crate) marks: Vec<String>,
    pub(crate) status: String,
    pub(crate) scope: String,
}

/// The contract wave of a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wave {
    /// The first backticked command of the wave's `Check:` line.
    pub(crate) check: Option<String>,
}

/// A valid plan's worktree graph; the wave chain is first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Graph {
    /// The plan path relative to the root.
    pub(crate) plan: String,
    /// The absolute plan path.
    pub(crate) path: PathBuf,
    pub(crate) slug: String,
    pub(crate) feature: String,
    pub(crate) feature_source: FeatureSource,
    pub(crate) state: Option<String>,
    pub(crate) federated: bool,
    /// The contract wave, when the plan has one.
    pub(crate) wave: Option<Wave>,
    pub(crate) chains: Vec<Chain>,
    pub(crate) steps: Vec<(String, WStep)>,
    pub(crate) critical_path: Vec<String>,
}

impl Graph {
    /// The step with this id.
    pub(crate) fn step(&self, id: &str) -> Option<&WStep> {
        self.steps.iter().find(|(k, _)| k == id).map(|(_, s)| s)
    }

    /// The chain with this id.
    pub(crate) fn chain(&self, id: &str) -> Option<&Chain> {
        self.chains.iter().find(|c| c.id == id)
    }
}

/// The state of one chain's branch.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the five facts of a chain, as the spine reports them"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChainState {
    pub(crate) complete: bool,
    pub(crate) merged: bool,
    pub(crate) failed: bool,
    pub(crate) exists: bool,
    pub(crate) tip: Option<String>,
    pub(crate) worktree: bool,
}

fn finding(check: &str, path: &str, line: Option<usize>, message: &str) -> Value {
    json!({"check": check, "path": path, "line": line, "message": message})
}

/// The messages of a graph's error findings, as the refusals join them.
pub(crate) fn messages(errors: &[Value]) -> String {
    errors
        .iter()
        .map(|e| e.get("message").and_then(Value::as_str).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("; ")
}

fn uniq(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in items {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

struct WaveItem {
    label: String,
    done: bool,
    line: usize,
    files: Vec<String>,
    covers: Vec<String>,
}

fn indent_of(line: &str) -> usize {
    line.chars().count() - line.trim_start_matches(is_py_space).chars().count()
}

fn wave_items(body: &[&str], first_line: usize) -> Vec<WaveItem> {
    let mut items = Vec::new();
    let mut i = 0;
    while let Some(first) = body.get(i) {
        let Some(m) = ITEM_RE.captures(first) else {
            i += 1;
            continue;
        };
        let ind = m.get(1).map_or(0, |g| g.as_str().chars().count());
        let label = py_strip(m.get(3).map_or("", |g| g.as_str()))
            .trim_end_matches(':')
            .to_owned();
        let label = py_strip(&label).to_owned();
        let done = m.get(2).is_some_and(|g| g.as_str() != " ");
        let (mut files, mut covers): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        // Which sub-bullet a continuation line belongs to: (is Files, its indent).
        let mut cur: Option<(bool, usize)> = None;
        let mut j = i + 1;
        for ln in body.iter().skip(i + 1) {
            if py_strip(ln).is_empty() {
                cur = None;
            } else {
                let indent = indent_of(ln);
                if indent <= ind {
                    break;
                }
                if let Some(sm) = SUB_RE.captures(ln) {
                    let is_files = sm.get(2).is_some_and(|g| g.as_str() == "Files");
                    cur = Some((
                        is_files,
                        sm.get(1).map_or(0, |g| g.as_str().chars().count()),
                    ));
                    let text = sm.get(3).map_or("", |g| g.as_str()).to_owned();
                    if is_files {
                        files.push(text);
                    } else {
                        covers.push(text);
                    }
                } else if BULLET_RE.is_match(ln) {
                    cur = None;
                } else if let Some((is_files, subind)) = cur
                    && indent > subind
                {
                    let text = py_strip(ln).to_owned();
                    if is_files {
                        files.push(text);
                    } else {
                        covers.push(text);
                    }
                } else {
                    cur = None;
                }
            }
            j += 1;
        }
        items.push(WaveItem {
            label,
            done,
            line: first_line + i,
            files: file_tokens(&files.join(", ")),
            covers: ID_RE
                .find_iter(&covers.join(" "))
                .map(|f| f.as_str().to_owned())
                .collect(),
        });
        i = j;
    }
    items
}

/// The items and the check of the Contract wave section, `None` without the heading.
fn wave_section(lines: &[&str]) -> Option<(Vec<WaveItem>, Option<String>)> {
    let mut found = None;
    let mut fence = false;
    for (i, ln) in lines.iter().enumerate() {
        if FENCE_RE.is_match(ln) {
            fence = !fence;
        } else if !fence && let Some(m) = WAVE_RE.captures(ln) {
            found = Some((i + 1, m.get(1).map_or(0, |g| g.as_str().len())));
            break;
        }
    }
    let (start, level) = found?;
    let mut end = lines.len();
    fence = false;
    for (j, ln) in lines.iter().enumerate().skip(start) {
        if FENCE_RE.is_match(ln) {
            fence = !fence;
        } else if !fence
            && let Some(h) = HEAD_RE.captures(ln)
            && h.get(1).map_or(0, |g| g.as_str().len()) <= level
        {
            end = j;
            break;
        }
    }
    let body = lines.get(start..end).unwrap_or_default();
    let mut check: Option<String> = None;
    for ln in body {
        if check.is_none()
            && let Some(cm) = CHECK_RE.captures(ln)
        {
            let text = cm.get(1).map_or("", |g| g.as_str());
            check = TICK_RE
                .captures(text)
                .map(|t| py_strip(t.get(1).map_or("", |g| g.as_str())).to_owned());
        }
    }
    Some((wave_items(body, start + 1), check))
}

/// A pipeline whose slug is empty or shared with an earlier one cannot get a branch.
fn slug_errors(chains: &[Chain], shown: &str) -> Vec<Value> {
    let mut errors = Vec::new();
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for c in chains {
        if c.slug.is_empty() {
            errors.push(finding(
                "worktree-slug",
                shown,
                None,
                &format!("pipeline {} has an empty slug", repr(&c.id)),
            ));
        } else if let Some((_, first)) = seen.iter().find(|(s, _)| *s == c.slug) {
            errors.push(finding(
                "worktree-slug",
                shown,
                None,
                &format!("pipelines {first} and {} share the slug {}", c.id, c.slug),
            ));
        } else {
            seen.push((&c.slug, &c.id));
        }
    }
    errors
}

/// The contract-wave chain and its step, which is added to `steps`; `None` without items.
fn wave_chain(
    root: &Path,
    slug: &str,
    items: &[WaveItem],
    steps: &mut Vec<(String, WStep)>,
) -> Option<Chain> {
    let first = items.first()?;
    let files = uniq(items.iter().flat_map(|it| it.files.clone()));
    let wave_step = WStep {
        pipeline: Some(WAVE.to_owned()),
        title: items
            .iter()
            .map(|it| it.label.as_str())
            .collect::<Vec<_>>()
            .join("; "),
        files: files.clone(),
        covers: uniq(items.iter().flat_map(|it| it.covers.clone())),
        done: items.iter().all(|it| it.done),
        line: first.line,
    };
    match steps.iter_mut().find(|(k, _)| k == WAVE) {
        Some(slot) => slot.1 = wave_step,
        None => steps.push((WAVE.to_owned(), wave_step)),
    }
    Some(Chain {
        id: WAVE.to_owned(),
        slug: WAVE.to_owned(),
        branch: pipeline_branch(slug, WAVE),
        path: worktree_path(root, WAVE),
        steps: vec![WAVE.to_owned()],
        depends_on: Vec::new(),
        files,
        marks: Vec::new(),
        status: "pending".to_owned(),
        scope: "contract wave".to_owned(),
    })
}

/// What a plan graph refused with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Invalid {
    /// `{check, path, line, message}` objects.
    pub(crate) errors: Vec<Value>,
}

/// The worktree graph of `plan`: the plan's `args` graph plus the contract-wave
/// chain, feature branch and per-chain branches, paths and file sets.
///
/// # Errors
/// The plan's own graph errors, an invalid feature branch line, or an empty or
/// shared pipeline slug.
pub(crate) fn graph(root: &Path, plan: &Path) -> Result<Graph, Invalid> {
    let root = abspath(root);
    let file = abspath(&resolve(&root, plan));
    let shown = rel(&root, &file);
    let a = args(&root, &file).map_err(|invalid| Invalid {
        errors: invalid.errors,
    })?;
    let slug = plan_slug(&file);
    let text = read(&file);
    let fb = resolve_feature(&root, &slug, &text);
    if let Some(error) = &fb.error {
        return Err(Invalid {
            errors: vec![finding("feature-branch", &shown, fb.line, error)],
        });
    }
    let sec = wave_section(&splitlines(&text));
    let (items, check) = match sec {
        Some((items, check)) if !items.is_empty() => (items, check),
        _ => (Vec::new(), None),
    };
    let mut steps: Vec<(String, WStep)> = a
        .steps
        .0
        .iter()
        .map(|(sid, s)| {
            (
                sid.clone(),
                WStep {
                    pipeline: s.pipeline.clone(),
                    title: s.title.clone(),
                    files: s.files.clone(),
                    covers: s.covers.clone(),
                    done: s.done,
                    line: s.line,
                },
            )
        })
        .collect();
    let mut chains: Vec<Chain> = wave_chain(&root, &slug, &items, &mut steps)
        .into_iter()
        .collect();
    for p in &a.pipelines {
        let mut files = p.files.clone();
        for sid in &p.steps {
            if let Some((_, s)) = steps.iter().find(|(k, _)| k == sid) {
                files.extend(s.files.iter().cloned());
            }
        }
        let wave_dep = (!items.is_empty()).then(|| WAVE.to_owned());
        chains.push(Chain {
            id: p.id.clone(),
            slug: pipeline_slug(&p.id),
            branch: pipeline_branch(&slug, &p.id),
            path: worktree_path(&root, &p.id),
            steps: p.steps.clone(),
            depends_on: wave_dep
                .into_iter()
                .chain(p.depends_on.iter().cloned())
                .collect(),
            files: uniq(files),
            marks: p.marks.clone(),
            status: p.status.clone(),
            scope: p.scope.clone(),
        });
    }
    let errors = slug_errors(&chains, &shown);
    if !errors.is_empty() {
        return Err(Invalid { errors });
    }
    Ok(Graph {
        plan: shown,
        path: file,
        slug,
        feature: fb.name,
        feature_source: fb.source,
        state: a.state.clone(),
        federated: a.federated,
        wave: (!items.is_empty()).then_some(Wave { check }),
        chains,
        steps,
        critical_path: a.critical_path.clone(),
    })
}

/// The step ids done: the `Hex-Step:` trailers reachable from the feature branch and
/// every chain branch that exists, plus the steps whose plan checkbox is checked.
pub(crate) fn done_steps(root: &Path, g: &Graph) -> HashSet<String> {
    let refs: Vec<String> = std::iter::once(head(&g.feature))
        .chain(g.chains.iter().map(|c| head(&c.branch)))
        .filter(|r| rev(root, r).is_some())
        .collect();
    let mut out: HashSet<String> = HashSet::new();
    if !refs.is_empty() {
        out.extend(step_trailers(root, &refs).unwrap_or_default());
    }
    out.extend(
        g.steps
            .iter()
            .filter(|(_, s)| s.done)
            .map(|(k, _)| k.clone()),
    );
    out
}

/// Per chain: complete (every step done or the row merged), merged, failed, whether the
/// branch exists, its tip and whether its worktree is registered.
pub(crate) fn chain_state(
    root: &Path,
    g: &Graph,
    done: Option<&HashSet<String>>,
) -> HashMap<String, ChainState> {
    let computed;
    let done = if let Some(d) = done {
        d
    } else {
        computed = done_steps(root, g);
        &computed
    };
    let feature_tip = rev(root, &head(&g.feature));
    let regs = registered(root);
    let in_feature: HashSet<String> = feature_tip
        .as_ref()
        .and_then(|tip| step_trailers(root, std::slice::from_ref(tip)))
        .unwrap_or_default()
        .into_iter()
        .collect();
    let mut out = HashMap::new();
    for c in &g.chains {
        let tip = rev(root, &head(&c.branch));
        let merged_row = c.status == "merged";
        let complete = merged_row || c.steps.iter().all(|s| done.contains(s));
        // A fresh branch sits at its producers' tip, already in the feature branch: merged
        // needs complete. A reaped branch is gone: its step commits in the feature branch
        // show the merge.
        let merged = merged_row
            || (complete
                && feature_tip.as_ref().is_some_and(|ft| match &tip {
                    Some(t) => is_anc(root, t, ft),
                    None => c.steps.iter().all(|s| in_feature.contains(s)),
                }));
        out.insert(
            c.id.clone(),
            ChainState {
                complete,
                merged,
                failed: c.status == "failed",
                exists: tip.is_some(),
                tip,
                worktree: regs.contains_key(&real(&c.path)),
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git;

    const PLAN: &str = "# Plan: t\n\n## Status\n\n- State:   executing\n\n\
| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|\n\
| P1 | C-001 | `a/` | 1 | — | | pending |\n\
| P2 | C-002 | `b.rs` | 2 | P1 | | pending |\n\n\
**Critical path:** P1 → P2\n\n\
### Contract wave\n\n\
- [ ] **Stubs:** the stubs\n  - Files: `w/one.rs`,\n    `w/two.rs`\n  - Covers: C-009\n\n\
Check: `true`\n\n\
### Steps\n\n\
- [ ] **Step P1.1:** first\n  - Files: `a/x.rs`\n";

    fn gitc(dir: &Path, args: &[&str]) {
        let env = [
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_AUTHOR_NAME", "t"),
            ("GIT_AUTHOR_EMAIL", "t@example.com"),
            ("GIT_COMMITTER_NAME", "t"),
            ("GIT_COMMITTER_EMAIL", "t@example.com"),
        ];
        let out = git::run_with(dir, args, &env);
        assert!(out.success(), "git {args:?}: {}", out.stderr);
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        gitc(dir.path(), &["init", "-q", "-b", "main"]);
        std::fs::create_dir_all(dir.path().join(".agents/plans")).expect("mkdir");
        std::fs::write(dir.path().join(".agents/plans/p.md"), PLAN).expect("plan");
        gitc(dir.path(), &["add", "-A"]);
        gitc(dir.path(), &["commit", "-q", "-m", "init"]);
        dir
    }

    fn plan() -> &'static Path {
        Path::new(".agents/plans/p.md")
    }

    #[test]
    fn the_wave_becomes_the_first_chain_every_pipeline_depends_on() {
        let dir = repo();
        let g = graph(dir.path(), plan()).expect("graph");
        let ids: Vec<&str> = g.chains.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["wave", "P1", "P2"]);
        assert_eq!(
            g.wave,
            Some(Wave {
                check: Some("true".to_owned())
            })
        );
        assert_eq!(g.chains[0].files, ["w/one.rs", "w/two.rs"]);
        assert_eq!(g.chains[1].depends_on, ["wave"]);
        assert_eq!(g.chains[1].files, ["a/", "a/x.rs"]);
        assert_eq!(g.chains[2].depends_on, ["wave", "P1"]);
        assert_eq!(g.chains[0].branch, "hex/p--wave");
        assert_eq!(
            (g.feature.as_str(), g.feature_source),
            ("hex/p", FeatureSource::New)
        );
        let wave = g.step(WAVE).expect("wave step");
        assert_eq!(
            (
                wave.title.as_str(),
                wave.covers.as_slice(),
                wave.done,
                wave.line
            ),
            ("Stubs", &["C-009".to_owned()][..], false, 16)
        );
    }

    #[test]
    fn a_recorded_trunk_feature_is_a_graph_error() {
        let dir = repo();
        let text = PLAN.replace(
            "- State:   executing\n",
            "- State:   executing\n- Feature-branch: main\n",
        );
        std::fs::write(dir.path().join(".agents/plans/p.md"), text).expect("plan");
        let err = graph(dir.path(), plan()).expect_err("trunk");
        assert_eq!(err.errors[0]["check"], "feature-branch");
        assert_eq!(err.errors[0]["line"], 6);
        assert_eq!(
            err.errors[0]["message"],
            "feature branch 'main' is the trunk"
        );
    }

    #[test]
    fn trailers_mark_steps_done_and_the_feature_tip_marks_a_chain_merged() {
        let dir = repo();
        let root = dir.path();
        let g = graph(root, plan()).expect("graph");
        let st = chain_state(root, &g, None);
        assert!(!st["wave"].complete && !st["wave"].exists && st["wave"].tip.is_none());
        gitc(root, &["branch", "hex/p--wave"]);
        gitc(root, &["switch", "-q", "hex/p--wave"]);
        gitc(
            root,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "stubs",
                "-m",
                "Hex-Step: wave",
            ],
        );
        gitc(root, &["switch", "-q", "main"]);
        let done = done_steps(root, &g);
        assert!(done.contains(WAVE) && !done.contains("P1.1"));
        let st = chain_state(root, &g, None);
        assert!(st["wave"].complete && st["wave"].exists && !st["wave"].merged);
        assert!(!st["P1"].complete);
        gitc(root, &["branch", "hex/p", "hex/p--wave"]);
        let st = chain_state(root, &g, None);
        assert!(st["wave"].merged, "the tip is in the feature branch");
        gitc(root, &["branch", "-D", "hex/p--wave"]);
        let st = chain_state(root, &g, None);
        assert!(
            st["wave"].merged && !st["wave"].exists,
            "a reaped chain shows by its trailer"
        );
    }
}
