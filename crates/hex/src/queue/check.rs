//! The merge check: a commit range against the decisions it touches.
//!
//! A range is blocked when an open record holds one of its commits (the hold
//! sets) or when it changes a one-way path that nothing covers. The second
//! case raises one spine record per range head and path set, so a repeated
//! check of the same range raises nothing new.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::json;

use super::class::{self, Classification, Reason, Scope};
use super::fold;
use super::ledger::{self, Commit};
use super::session::{self, Session};
use super::store::{self, Queue, Stored};
use super::types::{
    Blocks, Class, Event, EventKind, Folded, Kind, Question, QuestionOption, Range, SCHEMA_VERSION,
    State,
};
use crate::report::Refusal;
use crate::{git, glob, ulid};

const SPINE: &str = "spine";
const WEEK_SECONDS: i64 = 7 * 24 * 3600;
/// The longest path list the question text carries; the rest reads "and N more".
const LISTED_CHARS: usize = 1_500;
/// A record holds at most this many `blocks.paths`.
const HELD_PATHS: usize = 64;

/// One decision that blocks a range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocking {
    /// The record id.
    pub id: String,
    /// Why it blocks.
    pub reason: String,
    /// The commits of the range that rest on it.
    pub shas: Vec<String>,
}

/// The verdict on a range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RangeCheck {
    /// True when the range may not merge yet.
    pub blocked: bool,
    /// The decisions in the way.
    pub blocking: Vec<Blocking>,
    /// The id of the record the check raised for an uncovered change.
    pub raised: Option<String>,
}

/// Where and when a record is raised: its goal, place and expiry.
pub(crate) struct Stamp {
    pub(crate) goal: String,
    pub(crate) branch: String,
    pub(crate) worktree: String,
    pub(crate) created: String,
    pub(crate) expires_at: String,
}

impl Stamp {
    /// The stamp of a record raised now in the goal session `session`.
    pub(crate) fn new(root: &Path, session: &Session) -> Result<Self, Refusal> {
        let goal = session.goal_file.clone().ok_or_else(|| {
            Refusal::new(
                "no goal session is running, so no decision can be raised",
                "start the goal with `hex goal start`",
            )
        })?;
        let start = jiff::Timestamp::now().as_second();
        let week = start.saturating_add(WEEK_SECONDS);
        // A deadline `goal::deadline_at` cannot read bounds nothing, so the one-week cap alone sets the expiry.
        let deadline = session
            .deadline
            .as_deref()
            .and_then(crate::goal::deadline_at)
            .map(jiff::Timestamp::as_second);
        Ok(Self {
            goal,
            branch: git::current_branch(root).unwrap_or_else(|| "HEAD".to_owned()),
            worktree: root.display().to_string(),
            created: timestamp(start)?,
            expires_at: timestamp(deadline.map_or(week, |at| at.min(week)))?,
        })
    }
}

fn timestamp(second: i64) -> Result<String, Refusal> {
    jiff::Timestamp::from_second(second)
        .map(|at| at.to_string())
        .map_err(|error| {
            Refusal::new(
                format!("the time {second} is out of range: {error}"),
                "report this as a defect in hex",
            )
        })
}

/// What [`publish_new`] wrote.
pub(crate) struct Published {
    /// The folded state of the new record.
    pub(crate) state: State,
    /// Set when the file system did not hold mode 0600.
    pub(crate) degraded: Option<&'static str>,
}

/// Publishes `question` and its first event, written by its raiser at
/// `base_sha`: `proceeded` on the recommendation for a `two_way` record,
/// `parked` for a `one_way` one.
pub(crate) fn publish_new(
    common_dir: &Path,
    question: &Question,
    base_sha: &str,
) -> Result<Published, Refusal> {
    let bytes = question
        .encode()
        .map_err(|error| Refusal::new(error.0, "keep to the record grammar and the queue caps"))?;
    let wrote = store::publish(common_dir, &question.id, "question.json", &bytes)?;
    let (kind, data) = match question.class {
        Class::TwoWay => (
            EventKind::Proceeded,
            json!({"option": question.recommended, "base_sha": base_sha}),
        ),
        Class::OneWay => (EventKind::Parked, json!({"base_sha": base_sha})),
    };
    let event = Event {
        schema_version: SCHEMA_VERSION,
        decision: question.id.clone(),
        kind,
        at: question.created.clone(),
        by: question.raised_by.clone(),
        data,
    };
    let event_wrote = store::append_event(common_dir, &event)?;
    let stored = Stored {
        question: question.clone(),
        answer: None,
        events: vec![event],
    };
    Ok(Published {
        state: fold::fold(&stored, &question.created)?.state,
        degraded: wrote.degraded.or(event_wrote.degraded),
    })
}

/// The commit `rev` names, as its full object name.
pub(crate) fn commit_sha(root: &Path, rev: &str) -> Option<String> {
    // A leading `-` would read as a git option.
    if rev.is_empty() || rev.starts_with('-') {
        return None;
    }
    let out = git::run(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    );
    let sha = out.stdout.trim();
    (out.success() && !sha.is_empty()).then(|| sha.to_owned())
}

fn resolve(root: &Path, range: &str) -> Result<Range, Refusal> {
    let bad = || {
        Refusal::new(
            format!("{range:?} is not a commit range a..b"),
            "name the range as `<base>..<head>`",
        )
    };
    let (base, head) = range.split_once("..").ok_or_else(bad)?;
    if head.starts_with('.') {
        return Err(bad());
    }
    let end = |rev: &str| {
        commit_sha(root, rev).ok_or_else(|| {
            Refusal::new(
                format!("{rev:?} is not a commit of this repository"),
                "name two commits or branches that exist",
            )
        })
    };
    Ok(Range {
        base: end(base)?,
        head: end(head)?,
    })
}

fn git_failed(what: &str, out: &git::Output) -> Refusal {
    let why = out.stderr.lines().next().unwrap_or_default();
    Refusal::new(
        format!("git {what} failed: {why}"),
        "check that the range names commits of this repository",
    )
}

/// The paths the merge of `range` changes, read from the diff against the
/// merge base; a rename counts as the delete and the add.
fn changed_paths(root: &Path, range: &Range) -> Result<Vec<String>, Refusal> {
    let spec = format!("{}...{}", range.base, range.head);
    let out = git::run(
        root,
        &[
            "diff",
            "--name-status",
            "--no-renames",
            "-z",
            "--no-ext-diff",
            &spec,
            "--",
        ],
    );
    if !out.success() {
        return Err(git_failed(&format!("diff {spec}"), &out));
    }
    let mut tokens = out.stdout.split('\0').filter(|token| !token.is_empty());
    let mut paths = BTreeSet::new();
    while tokens.next().is_some() {
        let Some(path) = tokens.next() else {
            return Err(Refusal::new(
                format!("git diff {spec} ended inside an entry"),
                "run the check again",
            ));
        };
        paths.insert(path.to_owned());
    }
    Ok(paths.into_iter().collect())
}

/// The `a..b` text git reads for `range`.
fn spec(range: &Range) -> String {
    format!("{}..{}", range.base, range.head)
}

fn commits(root: &Path, range: &Range) -> Result<Vec<Commit>, Refusal> {
    Ok(ledger::commits(
        root,
        &spec(range),
        &["Hex-Assumes", "Hex-Decided"],
    )?)
}

fn touches(blocks: &Blocks, commit: &Commit) -> bool {
    commit.files.iter().any(|file| {
        blocks
            .paths
            .iter()
            .any(|pattern| glob::matches(pattern, file, false))
    })
}

/// The commits of the range that rest on `view`: its trailer, a path glob or
/// a symbol, whose hits `symbols` already holds.
fn resting_on(
    view: &Folded,
    commits: &[Commit],
    symbols: &BTreeMap<&str, Vec<String>>,
) -> Vec<String> {
    let blocks = &view.question.blocks;
    let mut shas: Vec<String> = commits
        .iter()
        .filter(|commit| commit.trailers.contains(&view.question.id) || touches(blocks, commit))
        .map(|commit| commit.sha.clone())
        .collect();
    for symbol in &blocks.symbols {
        for sha in symbols.get(symbol.as_str()).into_iter().flatten() {
            if !shas.contains(sha) {
                shas.push(sha.clone());
            }
        }
    }
    shas
}

/// The parked, answered and frozen records that hold commits of the range.
fn holds(
    root: &Path,
    range: &Range,
    views: &[Folded],
    commits: &[Commit],
) -> Result<Vec<Blocking>, Refusal> {
    let mut found = Vec::new();
    let open: Vec<&Folded> = views
        .iter()
        .filter(|view| matches!(view.state, State::Parked | State::Answered | State::Frozen))
        .collect();
    // Each distinct symbol costs one `git log -G`, however many records name it.
    let mut symbols: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for symbol in open.iter().flat_map(|view| &view.question.blocks.symbols) {
        if !symbols.contains_key(symbol.as_str()) {
            let hits = ledger::symbol_hits(root, &spec(range), symbol)?;
            symbols.insert(symbol.as_str(), hits);
        }
    }
    for view in open {
        let shas = resting_on(view, commits, &symbols);
        if !shas.is_empty() {
            found.push(Blocking {
                id: view.question.id.clone(),
                reason: format!(
                    "the decision is {}, and {} commits of the range rest on it",
                    view.state.as_str(),
                    shas.len()
                ),
                shas,
            });
        }
    }
    Ok(found)
}

/// The one-way paths of a range that no decision covers.
#[derive(Default)]
struct Uncovered {
    paths: Vec<String>,
    rules: BTreeSet<String>,
    doors_sha: Option<String>,
}

/// True when the session pre-authorised every rule that matched.
fn preauthorised(found: &Classification) -> bool {
    found
        .reasons
        .iter()
        .all(|reason| found.preauthorised.contains(&reason.rule))
}

/// True when every commit touching `path` carries the trailer of an applied
/// `one_way` record whose `blocks.paths` match it.
fn trailer_covered(path: &str, commits: &[Commit], applied: &BTreeMap<&str, &[String]>) -> bool {
    let mut touching = commits
        .iter()
        .filter(|commit| commit.files.iter().any(|file| file == path))
        .peekable();
    touching.peek().is_some()
        && touching.all(|commit| {
            commit.trailers.iter().any(|trailer| {
                applied.get(trailer.as_str()).is_some_and(|globs| {
                    globs
                        .iter()
                        .any(|pattern| glob::matches(pattern, path, false))
                })
            })
        })
}

/// True when an applied spine-raised record names exactly this range.
fn range_covered(views: &[Folded], range: &Range) -> bool {
    views.iter().any(|view| {
        view.state == State::Applied
            && view.question.raised_by == SPINE
            && view.question.blocks.range.as_ref() == Some(range)
    })
}

fn uncovered(
    root: &Path,
    views: &[Folded],
    range: &Range,
    paths: &[String],
    commits: &[Commit],
) -> Option<Uncovered> {
    if paths.is_empty() || range_covered(views, range) {
        return None;
    }
    // One call settles the common range; only a one-way one is told apart per path.
    let all = class::classify(root, Scope::Paths(paths));
    if all.class == Class::TwoWay {
        return None;
    }
    // A reason names the path it matched. One that names none of `paths` (an
    // uncertain verdict, a path the classifier spells differently) belongs to no
    // path, so each path is then classified alone, as a path of its own would be.
    let mut by_path: BTreeMap<&str, Vec<Reason>> = BTreeMap::new();
    for reason in &all.reasons {
        by_path
            .entry(reason.matched.as_str())
            .or_default()
            .push(reason.clone());
    }
    let known: BTreeSet<&str> = paths.iter().map(String::as_str).collect();
    let attributable = by_path.keys().all(|matched| known.contains(matched));
    let applied: BTreeMap<&str, &[String]> = views
        .iter()
        .filter(|view| view.state == State::Applied && view.question.class == Class::OneWay)
        .map(|view| {
            (
                view.question.id.as_str(),
                view.question.blocks.paths.as_slice(),
            )
        })
        .collect();
    let mut found = Uncovered::default();
    for path in paths {
        let one = if attributable {
            let reasons = by_path.remove(path.as_str()).unwrap_or_default();
            Classification {
                class: if reasons.is_empty() {
                    Class::TwoWay
                } else {
                    Class::OneWay
                },
                reasons,
                doors_sha: all.doors_sha.clone(),
                preauthorised: all.preauthorised.clone(),
            }
        } else {
            class::classify(root, Scope::Paths(std::slice::from_ref(path)))
        };
        if one.class == Class::TwoWay
            || preauthorised(&one)
            || trailer_covered(path, commits, &applied)
        {
            continue;
        }
        found
            .rules
            .extend(one.reasons.iter().map(|reason| reason.rule.clone()));
        found.paths.push(path.clone());
        found.doors_sha = found.doors_sha.take().or(one.doors_sha);
    }
    (!found.paths.is_empty()).then_some(found)
}

/// The paths a raised record holds: at most [`HELD_PATHS`], in order.
fn held(found: &Uncovered) -> Vec<String> {
    found.paths.iter().take(HELD_PATHS).cloned().collect()
}

fn already_raised(views: &[Folded], range: &Range, found: &Uncovered) -> bool {
    let paths = held(found);
    views.iter().any(|view| {
        view.question.raised_by == SPINE
            && !view.state.is_terminal()
            && view.question.blocks.range.as_ref() == Some(range)
            && view.question.blocks.paths == paths
    })
}

fn listed(paths: &[String]) -> String {
    let mut used = 0;
    let kept: Vec<&str> = paths
        .iter()
        .map(String::as_str)
        .take_while(|path| {
            used += path.chars().count() + 2;
            used <= LISTED_CHARS
        })
        .collect();
    let list = kept.join(", ");
    match paths.len().checked_sub(kept.len()) {
        Some(rest) if rest > 0 => format!("{list} and {rest} more"),
        _ => list,
    }
}

fn option(key: &str, label: &str, consequence: &str) -> QuestionOption {
    QuestionOption {
        key: key.to_owned(),
        label: label.to_owned(),
        consequence: consequence.to_owned(),
        value: None,
    }
}

/// Raises the `one_way` record that holds the merge of `range`.
fn raise(
    root: &Path,
    common_dir: &Path,
    session: &Session,
    text: &str,
    range: &Range,
    found: &Uncovered,
) -> Result<String, Refusal> {
    let stamp = Stamp::new(root, session)?;
    let rules: Vec<String> = found.rules.iter().cloned().collect();
    let question = Question {
        schema_version: SCHEMA_VERSION,
        id: ulid::record_id(),
        kind: Kind::Decision,
        artifact: None,
        goal: stamp.goal,
        raised_by: SPINE.to_owned(),
        branch: stamp.branch,
        worktree: stamp.worktree,
        created: stamp.created,
        expires_at: stamp.expires_at,
        question: format!("Merge one-way change {} from {text}?", listed(&found.paths)),
        options: vec![
            option("a", "Merge", "The range merges with its one-way change."),
            option(
                "b",
                "Hold",
                "The range stays unmerged until the change is reworked.",
            ),
        ],
        recommended: "a".to_owned(),
        rationale: format!(
            "The range changes {} path(s) that the rules {} name, and no applied decision covers them.",
            found.paths.len(),
            rules.join(", ")
        ),
        blocks: Blocks {
            paths: held(found),
            range: Some(range.clone()),
            ..Blocks::default()
        },
        acts: Vec::new(),
        supersedes: None,
        caused_by: None,
        class: Class::OneWay,
        class_reasons: rules,
        doors_sha: found.doors_sha.clone(),
        source: None,
        source_rev: None,
    };
    publish_new(common_dir, &question, &range.base)?;
    Ok(question.id)
}

/// Refuses a queue the read left a record out of: that record may hold
/// commits of the range, and a check that cannot see it must not pass the range.
fn require_sound(queue: &Queue) -> Result<(), Refusal> {
    match queue.notes.first() {
        Some(note) => Err(Refusal::new(
            format!(
                "the queue holds a record that cannot be read, so what it holds is unknown: {note}"
            ),
            "repair or remove that record's files, then check again",
        )),
        None => Ok(()),
    }
}

fn reload(common_dir: &Path) -> Result<Vec<Folded>, Refusal> {
    let queue = store::read_queue(common_dir)?.unwrap_or_default();
    require_sound(&queue)?;
    Ok(fold::fold_all(&queue.records, &fold::now())?)
}

/// Checks the range `text` (`a..b`) in the repository at `root`.
///
/// A change that no decision covers raises one record when the goal session
/// keeps a queue; outside one the check only reads the holds.
///
/// # Errors
/// A [`Refusal`] when the queue directory is missing under a queue session, the
/// range names no commits, git cannot read it, a record cannot be written or
/// the queue holds a record the read left out.
pub(crate) fn check_range(root: &Path, text: &str) -> Result<RangeCheck, Refusal> {
    let (common_dir, queue) = store::load(root)?;
    require_sound(&queue)?;
    let session = session::current(root, session::client_id().as_deref()).map_err(|error| {
        Refusal::new(error.to_string(), "repair or remove the goal session file")
    })?;
    let hidden = session::other_goals(&common_dir, session.as_ref());
    let session = session.unwrap_or_default();
    let range = resolve(root, text)?;
    let paths = changed_paths(root, &range)?;
    let commits = commits(root, &range)?;
    let mut views = fold::fold_all(&queue.records, &fold::now())?;
    views.retain(|view| !hidden.contains(&view.question.goal));
    let mut raised = None;
    let mut uncovered_change = false;
    if session.queue_on()
        && let Some(found) = uncovered(root, &views, &range, &paths, &commits)
    {
        uncovered_change = true;
        if !already_raised(&views, &range, &found) {
            raised = Some(raise(root, &common_dir, &session, text, &range, &found)?);
            views = reload(&common_dir)?;
            views.retain(|view| !hidden.contains(&view.question.goal));
        }
    }
    let blocking = holds(root, &range, &views, &commits)?;
    Ok(RangeCheck {
        blocked: uncovered_change || !blocking.is_empty(),
        blocking,
        raised,
    })
}
