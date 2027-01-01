//! The worktree graph of a plan: the contract-wave chain, the pipeline chains,
//! derived progress (`progress`, `chain_state`) (`hexlib/worktree.py`).

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::cmd::{git, head, is_anc, real, registered, rev};
use super::names::{
    FeatureSource, WAVE, abspath, pipeline_branch, pipeline_slug, plan_slug, resolve_feature,
    worktree_path, worktrees_home,
};
use super::order::match_files;
use super::steps::{self, StepCommit};
use crate::plan::external::{External, Unmet};
use crate::plan::graph::{Step, read_graph};
use crate::plan::parse::{ID_RE, file_tokens, read, resolve};
use crate::py::{is_py_space, py_strip, re, rel, repr, splitlines};
use crate::refs::trunk;

static WAVE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(#{2,6})\s+Contract wave\b"));
static HEAD_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^(#{1,6})\s"));
static ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\s*)- \[([ xX])\] \*\*(.+?)\*\*\s*(.*)$"));
static SUB_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(\s+)[-*]\s+(Files|Covers|Stubs)(?:\s*\([^)]*\))?:\s*(.*)$"));
static BULLET_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*[-*]\s"));
static CHECK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\s*Check:\s*(.*)$"));
static FENCE_RE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(```|~~~)"));
static TICK_RE: LazyLock<Regex> = LazyLock::new(|| re(r"`([^`]+)`"));

/// One step of the graph (the contract wave is the step `wave`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WStep {
    pub(crate) pipeline: Option<String>,
    pub(crate) title: String,
    /// The paths of its `Files` and `Stubs` bullets, wrapped lines included.
    pub(crate) files: Vec<String>,
    /// Its `Files` say `none`, and it names no path.
    pub(crate) no_files: bool,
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
    /// `<plan-slug>/<pipeline id>` dependencies on other plans.
    pub(crate) external: Vec<String>,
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
    /// The external dependencies the feature branch does not meet; empty once merged.
    pub(crate) unmet: Vec<Unmet>,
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
    subs: Subs,
}

/// What the sub-bullets of a step or wave item declare.
#[derive(Default)]
struct Subs {
    files: Vec<String>,
    covers: Vec<String>,
    /// A `Files` bullet says `none`.
    none: bool,
}

fn indent_of(line: &str) -> usize {
    line.chars().count() - line.trim_start_matches(is_py_space).chars().count()
}

/// The entries of a file list without `none` and its variants (`none merged`), and whether one
/// was there.
fn real_files(tokens: Vec<String>) -> (Vec<String>, bool) {
    let all = tokens.len();
    let files: Vec<String> = tokens
        .into_iter()
        .filter(|t| t.split(is_py_space).next().unwrap_or(t).to_lowercase() != "none")
        .collect();
    let none = files.len() < all;
    (files, none)
}

/// A `Stubs` bullet also names types and functions; only its paths count.
fn is_path(token: &str) -> bool {
    token.contains(['/', '.'])
        && !token.contains(|c: char| is_py_space(c) || "()<>{}:;=".contains(c))
}

/// The sub-bullets below an item indented by `ind`, and the number of lines the item spans.
/// Wrapped lines are joined to their bullet, and so is the nested list of an empty bullet.
fn sub_bullets(body: &[&str], ind: usize) -> (Subs, usize) {
    // Each bullet: its key, its indent, its text.
    let mut bullets: Vec<(&str, usize, String)> = Vec::new();
    let mut nested = false;
    let mut open = false;
    let mut span = 0;
    for ln in body {
        if py_strip(ln).is_empty() {
            open &= nested;
        } else if indent_of(ln) <= ind {
            break;
        } else if let Some(m) = SUB_RE.captures(ln) {
            let text = |i: usize| m.get(i).map_or("", |g| g.as_str());
            bullets.push((text(2), text(1).chars().count(), text(3).to_owned()));
            open = true;
            nested = text(3).is_empty();
        } else if BULLET_RE.is_match(ln) && !nested {
            open = false;
        } else if let Some((_, _, text)) = bullets
            .last_mut()
            .filter(|(_, sub, _)| open && indent_of(ln) > *sub)
        {
            text.push_str(", ");
            text.push_str(py_strip(&BULLET_RE.replace(ln, "")));
        } else {
            open = false;
            nested = false;
        }
        span += 1;
    }
    let mut subs = Subs::default();
    for (key, _, text) in &bullets {
        match *key {
            "Covers" => subs
                .covers
                .extend(ID_RE.find_iter(text).map(|f| f.as_str().to_owned())),
            "Files" => {
                let (files, none) = real_files(file_tokens(text));
                subs.files.extend(files);
                subs.none |= none;
            }
            _ => {
                let paths = file_tokens(text).into_iter().filter(|t| is_path(t));
                subs.files.extend(paths);
            }
        }
    }
    (subs, span)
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
        let (subs, span) = sub_bullets(body.get(i + 1..).unwrap_or_default(), ind);
        items.push(WaveItem {
            label: py_strip(&label).to_owned(),
            done: m.get(2).is_some_and(|g| g.as_str() != " "),
            line: first_line + i,
            subs,
        });
        i += 1 + span;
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

/// The contract-wave chain at `path` and its step, which is added to `steps`; `None` without items.
fn wave_chain(
    path: PathBuf,
    slug: &str,
    items: &[WaveItem],
    steps: &mut Vec<(String, WStep)>,
) -> Option<Chain> {
    let first = items.first()?;
    let files = uniq(items.iter().flat_map(|it| it.subs.files.clone()));
    let wave_step = WStep {
        pipeline: Some(WAVE.to_owned()),
        title: items
            .iter()
            .map(|it| it.label.as_str())
            .collect::<Vec<_>>()
            .join("; "),
        no_files: files.is_empty() && items.iter().all(|it| it.subs.none),
        files: files.clone(),
        covers: uniq(items.iter().flat_map(|it| it.subs.covers.clone())),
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
        path,
        steps: vec![WAVE.to_owned()],
        depends_on: Vec::new(),
        external: Vec::new(),
        files,
        marks: Vec::new(),
        status: "pending".to_owned(),
        scope: "contract wave".to_owned(),
    })
}

/// The step `s` of the plan `lines`; a pipeline without step lines has its table row's files.
fn wstep(s: &Step, lines: &[&str]) -> WStep {
    let first = lines.get(s.line.wrapping_sub(1)).copied().unwrap_or("");
    let (files, none) = if py_strip(first).starts_with('|') {
        real_files(s.files.clone())
    } else {
        let body = lines.get(s.line..).unwrap_or_default();
        let (subs, _) = sub_bullets(body, indent_of(first));
        (uniq(subs.files), subs.none)
    };
    let no_files = none && files.is_empty();
    WStep {
        pipeline: s.pipeline.clone(),
        title: s.title.clone(),
        files,
        no_files,
        covers: s.covers.clone(),
        done: s.done,
        line: s.line,
    }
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
    let a = read_graph(&root, &file).map_err(|invalid| Invalid {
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
    let lines = splitlines(&text);
    let sec = wave_section(&lines);
    let (items, check) = match sec {
        Some((items, check)) if !items.is_empty() => (items, check),
        _ => (Vec::new(), None),
    };
    let mut steps: Vec<(String, WStep)> = a
        .steps
        .0
        .iter()
        .map(|(sid, s)| (sid.clone(), wstep(s, &lines)))
        .collect();
    let (home, regs) = (worktrees_home(&root), registered(&root));
    let path_of = |pid: &str| worktree_path(&home, &regs, &slug, pid);
    let mut chains: Vec<Chain> = wave_chain(path_of(WAVE), &slug, &items, &mut steps)
        .into_iter()
        .collect();
    for p in &a.pipelines {
        let (mut files, _) = real_files(p.files.clone());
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
            path: path_of(&p.id),
            steps: p.steps.clone(),
            depends_on: wave_dep
                .into_iter()
                .chain(p.depends_on.iter().cloned())
                .collect(),
            external: p.external.clone(),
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

/// The progress of a plan, from git and the plan's boxes.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    /// The step ids done: committed for this plan, ticked in it, or in a pipeline its table
    /// calls merged.
    pub(crate) done: HashSet<String>,
    /// The newest commit of each committed step.
    pub(crate) commits: HashMap<String, String>,
    /// `(step, sha)` of the open steps a commit names without saying whose step it is.
    pub(crate) unscoped: Vec<(String, String)>,
}

/// The commits that name a step id of `g`, whatever their plan: those the feature branch
/// reaches and, with `chains`, those every chain branch reaches.
fn step_commits(root: &Path, g: &Graph, chains: bool) -> Vec<StepCommit> {
    let log = |args: &[&str]| {
        let mut full = vec!["log"];
        full.extend_from_slice(args);
        let out = git(root, &full);
        out.success().then_some(out.stdout)
    };
    let feature = rev(root, &head(&g.feature));
    let own: Vec<String> = g
        .chains
        .iter()
        .filter(|_| chains)
        .filter_map(|c| rev(root, &head(&c.branch)))
        .collect();
    let revs: Vec<&str> = feature.iter().chain(&own).map(String::as_str).collect();
    if revs.is_empty() {
        return Vec::new();
    }
    let mut commits = steps::read(&log, &revs).unwrap_or_default();
    commits.retain(|c| g.step(&c.step).is_some());
    if commits.iter().any(|c| c.plan.is_none()) {
        let trunks: Vec<String> = trunk(root, "origin").map_or_default(|name| {
            [head(&name), format!("refs/remotes/origin/{name}")]
                .iter()
                .filter_map(|r| rev(root, r))
                .collect()
        });
        // With nothing to compare with, a chain branch may hold any older plan's commits.
        let plan = (feature.is_some() || !trunks.is_empty()).then_some(g.slug.as_str());
        let tips: Vec<(String, Option<&str>)> = feature
            .into_iter()
            .map(|sha| (sha, None))
            .chain(own.into_iter().map(|sha| (sha, plan)))
            .collect();
        steps::settle(&log, &mut commits, &trunks, &tips);
    }
    commits
}

/// The progress of `g`: the step commits of this plan on the feature branch and every chain
/// branch that exists, plus the steps the plan itself records.
pub(crate) fn progress(root: &Path, g: &Graph) -> Progress {
    let mut p = Progress::default();
    let ticked = g.steps.iter().filter(|(_, s)| s.done);
    p.done.extend(ticked.map(|(k, _)| k.clone()));
    let merged = g.chains.iter().filter(|c| c.status == "merged");
    p.done.extend(merged.flat_map(|c| c.steps.iter().cloned()));
    let (mine, others): (Vec<StepCommit>, Vec<StepCommit>) = step_commits(root, g, true)
        .into_iter()
        .partition(|c| c.plan.as_deref() == Some(g.slug.as_str()));
    for c in mine {
        p.done.insert(c.step.clone());
        p.commits.entry(c.step).or_insert(c.sha);
    }
    let open: Vec<&StepCommit> = others
        .iter()
        .filter(|c| c.plan.is_none() && !p.done.contains(&c.step))
        .collect();
    // Step ids repeat, so the trunk is full of other plans' old commits: only one that keeps to
    // the files of the step's chain can be this plan's.
    let landed: Vec<&str> = open
        .iter()
        .filter(|c| c.landed)
        .map(|c| c.sha.as_str())
        .collect();
    let touched = files_of(root, &landed);
    let fits = |c: &StepCommit| {
        let chain = g.chains.iter().find(|chain| chain.steps.contains(&c.step));
        let files = touched.get(&c.sha).filter(|files| !files.is_empty());
        files
            .zip(chain)
            .is_some_and(|(files, chain)| files.iter().all(|file| match_files(file, &chain.files)))
    };
    for c in open {
        if !p.unscoped.iter().any(|(step, _)| *step == c.step) && (!c.landed || fits(c)) {
            p.unscoped.push((c.step.clone(), c.sha.clone()));
        }
    }
    p
}

/// The files each commit of `shas` changed.
fn files_of(root: &Path, shas: &[&str]) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    // In parts: a command line on Windows holds about 700 commit ids.
    for part in shas.chunks(200) {
        let mut log = vec!["-c", "core.quotepath=off", "log", "--no-walk"];
        log.extend(["--name-only", "--format=%x00%H"]);
        log.extend_from_slice(part);
        for entry in git(root, &log).stdout.split('\0') {
            let mut lines = entry.lines().filter(|l| !l.is_empty()).map(str::to_owned);
            if let Some(sha) = lines.next() {
                out.insert(sha, lines.collect());
            }
        }
    }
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
        computed = progress(root, g).done;
        &computed
    };
    let feature_tip = rev(root, &head(&g.feature));
    let regs = registered(root);
    let landed: OnceCell<HashSet<String>> = OnceCell::new();
    let in_feature = |step: &String| {
        let steps = landed.get_or_init(|| {
            step_commits(root, g, false)
                .into_iter()
                .filter(|c| c.plan.as_deref() == Some(g.slug.as_str()))
                .map(|c| c.step)
                .collect()
        });
        steps.contains(step)
    };
    let mut out = HashMap::new();
    let mut external = External::new(root, &g.path, &g.feature);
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
                    None => c.steps.iter().all(in_feature),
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
                unmet: if merged {
                    Vec::new()
                } else {
                    external.unmet(&c.external)
                },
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
                "Hex-Step: wave\nHex-Plan: .agents/plans/p.md",
            ],
        );
        gitc(root, &["switch", "-q", "main"]);
        let done = progress(root, &g).done;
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
