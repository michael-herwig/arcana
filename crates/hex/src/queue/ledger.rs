//! The assumption ledger: commit trailers, derived rows and the hold sets.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::fold::{self, FoldError};
use super::session::{self, SessionError};
use super::store::{self, StoreError};
use super::types::{EventKind, Folded, LedgerRow, State, Via};
use crate::git;
use crate::glob;
use crate::plan::graph::{self, Graph};
use crate::refs;
use crate::report::Refusal;
use crate::rundir;
use crate::state::homes::homes;
use crate::state::md_files;
use crate::state::memory::find_memory;
use crate::worktree::names::{plan_slug, slug};
use crate::worktree::steps;

/// A ledger question the queue, the plan or git could not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerError(Refusal);

impl LedgerError {
    fn new(error: impl Into<String>, fix: impl Into<String>) -> Self {
        Self(Refusal::new(error, fix))
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for LedgerError {}

impl From<StoreError> for LedgerError {
    fn from(error: StoreError) -> Self {
        Self(error.into())
    }
}

impl From<FoldError> for LedgerError {
    fn from(error: FoldError) -> Self {
        Self(error.into())
    }
}

impl From<SessionError> for LedgerError {
    fn from(error: SessionError) -> Self {
        Self::new(error.0, "repair or remove the goal session file")
    }
}

impl From<LedgerError> for Refusal {
    fn from(error: LedgerError) -> Self {
        error.0
    }
}

/// A step a decision holds back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldStep {
    /// `<plan-slug>/<step id>`.
    pub step: String,
    /// The record that holds it.
    pub decision: String,
}

/// What the open decisions withhold from the run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Withheld {
    /// Steps and their plan-DAG descendants.
    pub steps: Vec<HeldStep>,
    /// Track ids.
    pub tracks: Vec<String>,
}

/// The plan file named by `plan` (its slug or file stem), searched in the plans home.
pub(crate) fn plan_file(root: &Path, plan: &str) -> Option<PathBuf> {
    // A record may name the plan by its file stem (`plan_t1`); the slug is the key.
    let wanted = slug(plan);
    let memory = find_memory(root);
    let home = homes(memory.as_deref()).path(root, "plans")?;
    md_files(&home)
        .into_iter()
        .find(|file| plan_slug(file) == wanted)
}

/// The plans a decision names, each read once as a pipeline graph.
struct Dag<'a> {
    root: &'a Path,
    graphs: BTreeMap<String, Option<Graph>>,
}

impl<'a> Dag<'a> {
    fn new(root: &'a Path) -> Self {
        Self {
            root,
            graphs: BTreeMap::new(),
        }
    }

    /// The graph of plan `slug`; `None` when the plans home holds no such plan.
    fn graph(&mut self, slug: &str) -> Result<Option<&Graph>, LedgerError> {
        if !self.graphs.contains_key(slug) {
            let loaded = load_graph(self.root, slug)?;
            self.graphs.insert(slug.to_owned(), loaded);
        }
        Ok(self.graphs.get(slug).and_then(Option::as_ref))
    }

    /// `blocked` and every step after it in the plan DAG, as
    /// `<plan-slug>/<step id>`. A step the plan does not hold covers itself.
    ///
    /// # Errors
    /// [`LedgerError`] naming the plan file when it exists but holds no valid graph.
    fn covered(&mut self, blocked: &str) -> Result<Vec<String>, LedgerError> {
        let Some((named, step)) = blocked.split_once('/') else {
            return Ok(vec![blocked.to_owned()]);
        };
        let slug = slug(named);
        let blocked = keyed(blocked);
        let slug = slug.as_str();
        let Some(graph) = self.graph(slug)? else {
            return Ok(vec![blocked]);
        };
        let Some(own) = graph
            .pipelines
            .iter()
            .find(|p| p.id == step || p.steps.iter().any(|s| s == step))
        else {
            return Ok(vec![blocked]);
        };
        let mut reached: BTreeSet<&str> = BTreeSet::from([own.id.as_str()]);
        loop {
            let before = reached.len();
            for p in &graph.pipelines {
                if p.depends_on.iter().any(|d| reached.contains(d.as_str())) {
                    reached.insert(p.id.as_str());
                }
            }
            if reached.len() == before {
                break;
            }
        }
        Ok(graph
            .pipelines
            .iter()
            .filter(|p| reached.contains(p.id.as_str()))
            .flat_map(|p| {
                let from = if p.id == own.id {
                    p.steps.iter().position(|s| s == step).unwrap_or(0)
                } else {
                    0
                };
                p.steps.iter().skip(from)
            })
            .map(|s| format!("{slug}/{s}"))
            .collect())
    }
}

/// `blocked` keyed by the plan slug: held steps and `hex next` use the slug, so a
/// record naming the plan by its file stem must match too.
fn keyed(blocked: &str) -> String {
    blocked.split_once('/').map_or_else(
        || blocked.to_owned(),
        |(named, step)| format!("{}/{step}", slug(named)),
    )
}

/// Reads plan `slug` as a graph. A plan the home does not hold is `None`, so
/// its step covers only itself; a plan that exists but does not parse is an
/// error, because the steps it would add to the hold are unknown.
fn load_graph(root: &Path, slug: &str) -> Result<Option<Graph>, LedgerError> {
    let Some(file) = plan_file(root, slug) else {
        return Ok(None);
    };
    graph::read_graph(root, &file).map(Some).map_err(|invalid| {
        let why = invalid
            .errors
            .first()
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("no pipeline graph");
        LedgerError::new(
            format!("plan {} holds no valid graph: {why}", file.display()),
            "repair the plan, then run it again",
        )
    })
}

/// The folded queue, for the readers that gate the run.
///
/// # Errors
/// [`LedgerError`] naming the first record the read left out: such a record
/// may hold steps, tracks or commits, and a gate that cannot see it would
/// let them through.
fn views(common_dir: &Path) -> Result<Vec<Folded>, LedgerError> {
    let queue = store::read_queue(common_dir)?.unwrap_or_default();
    if let Some(note) = queue.notes.first() {
        return Err(LedgerError::new(
            format!(
                "the queue holds a record that cannot be read, so what it holds is unknown: {note}"
            ),
            "repair or remove that record's files, then run it again",
        ));
    }
    Ok(fold::fold_all(&queue.records, &fold::now())?)
}

/// [`views`] without the records of the goal files in `hidden`.
fn views_without(common_dir: &Path, hidden: &BTreeSet<String>) -> Result<Vec<Folded>, LedgerError> {
    let mut views = views(common_dir)?;
    views.retain(|view| !hidden.contains(&view.question.goal));
    Ok(views)
}

/// The steps and tracks the parked, answered and frozen records of `views` hold.
fn hold_sets(root: &Path, views: &[Folded]) -> Result<Withheld, LedgerError> {
    let mut dag = Dag::new(root);
    let mut steps = BTreeSet::new();
    let mut tracks = BTreeSet::new();
    for view in views
        .iter()
        .filter(|v| matches!(v.state, State::Parked | State::Answered | State::Frozen))
    {
        for blocked in &view.question.blocks.steps {
            for step in dag.covered(blocked)? {
                steps.insert((step, view.question.id.clone()));
            }
        }
        tracks.extend(view.question.blocks.tracks.iter().cloned());
    }
    Ok(Withheld {
        steps: steps
            .into_iter()
            .map(|(step, decision)| HeldStep { step, decision })
            .collect(),
        tracks: tracks.into_iter().collect(),
    })
}

/// The `Hex-Assumes:` and `Hex-Decided:` trailer lines for a commit of `step`
/// (`<plan-slug>/<step id>`): one for each `assumed` or `applied` record whose
/// `blocks.steps` name `step` or a plan-DAG ancestor of it. Records of the other
/// live goal loops, as seen from `root`, are left out.
///
/// # Errors
/// [`LedgerError`] naming the record when a `parked`, `answered` or `frozen`
/// record withholds `step`, or when the queue does not read.
pub fn trailers_for(
    root: &Path,
    common_dir: &Path,
    step: &str,
) -> Result<Vec<String>, LedgerError> {
    trailers_at(root, root, common_dir, step)
}

/// [`trailers_for`] for a commit of the worktree `wt`, whose loop may not be
/// `root`'s; the plans are read in `root`.
pub(crate) fn trailers_at(
    root: &Path,
    wt: &Path,
    common_dir: &Path,
    step: &str,
) -> Result<Vec<String>, LedgerError> {
    let loop_of = session::of_commit(wt, root)?;
    let hidden = session::other_goals(common_dir, loop_of.as_ref());
    let views = views_without(common_dir, &hidden)?;
    if let Some(held) = hold_sets(root, &views)?
        .steps
        .iter()
        .find(|held| held.step == step)
    {
        return Err(LedgerError::new(
            format!("step {step} is withheld by decision {}", held.decision),
            format!(
                "settle the decision first: `hex queue show {}`",
                held.decision
            ),
        ));
    }
    let mut dag = Dag::new(root);
    let mut lines = BTreeSet::new();
    for view in &views {
        let key = match view.state {
            State::Assumed => "Hex-Assumes",
            State::Applied => "Hex-Decided",
            _ => continue,
        };
        for blocked in &view.question.blocks.steps {
            // An assumed or applied record is no hold: a plan that no longer parses
            // covers only the record's own step, so it cannot refuse unrelated commits.
            let covered = dag
                .covered(blocked)
                .unwrap_or_else(|_| vec![keyed(blocked)]);
            if covered.iter().any(|s| s == step) {
                lines.insert(format!("{key}: {}", view.question.id));
                break;
            }
        }
    }
    Ok(lines.into_iter().collect())
}

/// The steps and tracks the decisions of the queue under `root` withhold, those
/// of the other live goal loops left out.
///
/// # Errors
/// [`LedgerError`] when the queue does not read, a record is left out of it or
/// a plan a record names does not parse.
pub fn withheld(root: &Path) -> Result<Withheld, LedgerError> {
    let common_dir = rundir::common_dir(root).map_err(StoreError::Run)?;
    let hidden = session::hidden_goals(root, &common_dir)?;
    withheld_without(root, &common_dir, &hidden)
}

/// [`withheld`] without the records of the goal files in `hidden`.
pub(crate) fn withheld_without(
    root: &Path,
    common_dir: &Path,
    hidden: &BTreeSet<String>,
) -> Result<Withheld, LedgerError> {
    hold_sets(root, &views_without(common_dir, hidden)?)
}

/// One commit of a range: the trailer values it carries and the paths it touches.
pub(crate) struct Commit {
    pub(crate) sha: String,
    pub(crate) trailers: Vec<String>,
    pub(crate) files: Vec<String>,
}

/// Runs `git args` in `root`; a failure names the command and git's complaint.
fn git_out(root: &Path, args: &[&str]) -> Result<String, LedgerError> {
    let out = git::run(root, args);
    if out.success() {
        Ok(out.stdout)
    } else {
        Err(LedgerError::new(
            format!("git {} failed: {}", args.join(" "), out.stderr.trim()),
            "check that the repository and the decision's base commit exist",
        ))
    }
}

/// The commits of `range` with the values of the trailers `keys` and the
/// paths each touches. A rename counts as the delete and the add, so a path
/// glob sees both ends.
pub(crate) fn commits(root: &Path, range: &str, keys: &[&str]) -> Result<Vec<Commit>, LedgerError> {
    let wanted: Vec<String> = keys.iter().map(|key| format!("key={key}")).collect();
    let format = format!(
        "--format=%x01%H%x09%(trailers:{},valueonly,separator=%x2C)",
        wanted.join(",")
    );
    let out = git_out(
        root,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--no-renames",
            "--name-only",
            &format,
            range,
            "--",
        ],
    )?;
    Ok(out
        .split('\x01')
        .skip(1)
        .map(|chunk| {
            let mut lines = chunk.lines();
            let head = lines.next().unwrap_or_default();
            let (sha, trailers) = head.split_once('\t').unwrap_or((head, ""));
            Commit {
                sha: sha.to_owned(),
                trailers: trailers.split(',').map(|v| v.trim().to_owned()).collect(),
                files: lines
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect(),
            }
        })
        .collect())
}

/// The commits of `range` whose diff adds or removes the literal `symbol`.
pub(crate) fn symbol_hits(
    root: &Path,
    range: &str,
    symbol: &str,
) -> Result<Vec<String>, LedgerError> {
    let pattern = format!("-G{}", escape(symbol));
    let out = git_out(root, &["log", "--format=%H", &pattern, range, "--"])?;
    Ok(out.lines().map(str::to_owned).collect())
}

/// `literal` with every extended-regex metacharacter escaped.
fn escape(literal: &str) -> String {
    let mut out = String::with_capacity(literal.len());
    for c in literal.chars() {
        if "\\.[]{}()*+?^$|".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The repository the rows are derived from.
struct Repo<'a> {
    root: &'a Path,
    trunks: Vec<String>,
    has_remotes: bool,
    /// `(pushed, merged)` of each commit asked about, so a commit shared by
    /// several records costs its git calls once.
    standing: RefCell<BTreeMap<String, (bool, bool)>>,
}

impl<'a> Repo<'a> {
    fn new(root: &'a Path) -> Self {
        let trunks = refs::trunk(root, "origin").map_or_default(|name| {
            vec![
                format!("refs/heads/{name}"),
                format!("refs/remotes/origin/{name}"),
            ]
        });
        let remotes = git::run(
            root,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(refname)",
                "refs/remotes",
            ],
        );
        Self {
            root,
            trunks,
            has_remotes: !remotes.stdout.trim().is_empty(),
            standing: RefCell::new(BTreeMap::new()),
        }
    }

    /// The local `hex/*` branches, which carry the loop's commits.
    fn loop_branches(&self) -> Result<Vec<String>, LedgerError> {
        let out = git_out(
            self.root,
            &["for-each-ref", "--format=%(refname)", "refs/heads/hex/"],
        )?;
        Ok(out
            .lines()
            .filter_map(|line| line.strip_prefix("refs/heads/"))
            .map(str::to_owned)
            .collect())
    }

    /// Whether `sha` is pushed and whether it is merged, asked of git once.
    fn standing(&self, sha: &str) -> (bool, bool) {
        let known = self.standing.borrow().get(sha).copied();
        known.unwrap_or_else(|| {
            let both = (self.pushed(sha), self.merged(sha));
            self.standing.borrow_mut().insert(sha.to_owned(), both);
            both
        })
    }

    /// Reachable from a remote-tracking ref; unknown counts as pushed.
    fn pushed(&self, sha: &str) -> bool {
        if !self.has_remotes {
            return true;
        }
        let out = git::run(
            self.root,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(refname)",
                "--contains",
                sha,
                "refs/remotes",
            ],
        );
        !out.success() || !out.stdout.trim().is_empty()
    }

    fn merged(&self, sha: &str) -> bool {
        self.trunks.iter().any(|trunk| {
            git::run(self.root, &["merge-base", "--is-ancestor", sha, trunk]).success()
        })
    }
}

/// The commit the run assumed from: the first `proceeded` event's `base_sha`,
/// else the first `parked` one. Anything but a hex object name is dropped,
/// since git would read a leading `-` as an option.
fn base_of(view: &Folded) -> Option<String> {
    let first = |kind| {
        view.events
            .iter()
            .filter(|event| event.kind == kind)
            .find_map(|event| event.data.get("base_sha").and_then(Value::as_str))
    };
    first(EventKind::Proceeded)
        .or_else(|| first(EventKind::Parked))
        .filter(|sha| is_object_name(sha))
        .map(str::to_owned)
}

fn is_object_name(sha: &str) -> bool {
    (7..=64).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The commits of `range` that rest on `view`, trailer before path before symbol.
fn hits(repo: &Repo<'_>, view: &Folded, range: &str) -> Result<Vec<(String, Via)>, LedgerError> {
    let blocks = &view.question.blocks;
    let mut found: Vec<(String, Via)> = Vec::new();
    for commit in commits(repo.root, range, &["Hex-Assumes"])? {
        let via = if commit.trailers.contains(&view.question.id) {
            Via::Trailer
        } else if commit.files.iter().any(|file| {
            blocks
                .paths
                .iter()
                .any(|glob| glob::matches(glob, file, false))
        }) {
            Via::Path
        } else {
            continue;
        };
        found.push((commit.sha, via));
    }
    for symbol in &blocks.symbols {
        for sha in symbol_hits(repo.root, range, symbol)? {
            if !found.iter().any(|(seen, _)| *seen == sha) {
                found.push((sha, Via::Symbol));
            }
        }
    }
    Ok(found)
}

/// The commits resting on record `id`, derived from git: those on a `hex/*`
/// branch since the record's base commit that carry its trailer, touch a
/// `blocks.paths` glob or change a `blocks.symbols` literal. A commit on
/// several branches is listed once, under the first.
///
/// # Errors
/// [`LedgerError`] when `id` is not in the queue, the queue holds a record the
/// read left out, or a git call fails.
pub fn rows(root: &Path, common_dir: &Path, id: &str) -> Result<Vec<LedgerRow>, LedgerError> {
    let views = views(common_dir)?;
    let view = views
        .iter()
        .find(|view| view.question.id == id)
        .ok_or_else(|| {
            LedgerError::new(
                format!("no decision matches {id:?}"),
                "list the ids with `hex queue list`",
            )
        })?;
    Ok(rows_of(root, &[view])?
        .into_iter()
        .next()
        .unwrap_or_default())
}

/// The rows of each of `views`, in order, from one repository read: the
/// trunk, the remotes and the branch list are looked up once, and a commit
/// that rests on several records is asked about once.
///
/// # Errors
/// [`LedgerError`] when a git call fails.
pub(crate) fn rows_of(root: &Path, views: &[&Folded]) -> Result<Vec<Vec<LedgerRow>>, LedgerError> {
    let mut repo: Option<(Repo<'_>, Vec<String>)> = None;
    let mut all = Vec::with_capacity(views.len());
    for view in views {
        let Some(base) = base_of(view) else {
            all.push(Vec::new());
            continue;
        };
        if repo.is_none() {
            let built = Repo::new(root);
            let branches = built.loop_branches()?;
            repo = Some((built, branches));
        }
        let mut rows: Vec<LedgerRow> = Vec::new();
        if let Some((repo, branches)) = &repo {
            for branch in branches {
                let range = format!("{base}..refs/heads/{branch}");
                for (sha, via) in hits(repo, view, &range)? {
                    if rows.iter().any(|row| row.sha == sha) {
                        continue;
                    }
                    let (pushed, merged) = repo.standing(&sha);
                    rows.push(LedgerRow {
                        pushed,
                        merged,
                        sha,
                        branch: branch.clone(),
                        via,
                    });
                }
            }
        }
        all.push(rows);
    }
    Ok(all)
}

/// The commits of a late "no", split by what the run may undo alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Partition {
    /// `trailer` rows that are neither pushed nor merged.
    pub(crate) revert: Vec<String>,
    /// The other `trailer` rows and every `path` and `symbol` row.
    pub(crate) escalate: Vec<String>,
}

/// Splits `rows` into the commits the run reverts and those a human decides on.
pub(crate) fn partition(rows: &[LedgerRow]) -> Partition {
    let mut split = Partition::default();
    for row in rows {
        let local = row.via == Via::Trailer && !row.pushed && !row.merged;
        let list = if local {
            &mut split.revert
        } else {
            &mut split.escalate
        };
        list.push(row.sha.clone());
    }
    split.revert.sort();
    split.escalate.sort();
    split
}

/// How a commit stands once the meta has undone it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reversal {
    /// A revert commit on a `hex/*` branch that holds it; the revert's sha.
    By(String),
    /// No local `hex/*` branch holds it any more.
    Removed,
    /// Still held and not reverted, or git could not say.
    Open,
}

/// Looks for the revert of `sha` on the local `hex/*` branches holding it.
pub(crate) fn reversal(root: &Path, sha: &str) -> Reversal {
    if !is_object_name(sha) {
        return Reversal::Open;
    }
    let held = git::run(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "--contains",
            sha,
            "refs/heads/hex/",
        ],
    );
    if !held.success() {
        return Reversal::Open;
    }
    let branches: Vec<&str> = held.stdout.lines().filter(|b| !b.is_empty()).collect();
    if branches.is_empty() {
        return Reversal::Removed;
    }
    let marker = format!("This reverts commit {sha}");
    for branch in branches {
        let range = format!("{sha}..{branch}");
        let out = git::run(
            root,
            &[
                "log",
                "--format=%H",
                "--fixed-strings",
                "--grep",
                &marker,
                &range,
            ],
        );
        if let Some(found) = out.stdout.lines().find(|line| !line.is_empty()) {
            return Reversal::By(found.to_owned());
        }
    }
    Reversal::Open
}

/// The step commit `sha` finished and the slug of the plan it names, when it carries `Hex-Step:`.
pub(crate) fn step_of(root: &Path, sha: &str) -> Option<(String, Option<String>)> {
    if !is_object_name(sha) {
        return None;
    }
    let log = |args: &[&str]| {
        let out = git::run(root, &[&["log", "-1"], args, &["--"]].concat());
        out.success().then_some(out.stdout)
    };
    let commit = steps::read(&log, &[sha])?.into_iter().next()?;
    Some((commit.step, commit.plan))
}

/// The workers still live on a decision's tracks: a report with `Workers live`
/// above 0, whose track the decision blocks and whose branch holds a row.
///
/// # Errors
/// [`LedgerError`] when the goal's track reports do not read.
pub(crate) fn live_workers(
    common_dir: &Path,
    view: &Folded,
    rows: &[LedgerRow],
) -> Result<Vec<String>, LedgerError> {
    let tracks = &view.question.blocks.tracks;
    if tracks.is_empty() {
        return Ok(Vec::new());
    }
    let goal = Path::new(&view.question.goal)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .ok_or_else(|| {
            LedgerError::new(
                format!("the goal file {:?} has no name", view.question.goal),
                "repair the record's goal field",
            )
        })?;
    let headers = crate::track::read_all(common_dir, goal).map_err(|error| {
        LedgerError::new(error.to_string(), "repair or remove the track report")
    })?;
    Ok(headers
        .into_iter()
        .filter(|header| {
            header.workers_live > 0
                && tracks.contains(&header.track)
                && rows.iter().any(|row| row.branch == header.branch)
        })
        .map(|header| {
            format!(
                "{} on {}: {} live",
                header.track, header.branch, header.workers_live
            )
        })
        .collect())
}
