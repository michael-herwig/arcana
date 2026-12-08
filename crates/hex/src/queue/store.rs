//! Reading and publishing the files of `hex/queue/<id>/`.
//!
//! Every file goes through [`crate::rundir`], so a read refuses a symlink, a
//! second hard link, a foreign owner and a loose mode. A record with any
//! refused file is left out of the queue with a note, never half read.

use std::fmt;
use std::path::{Path, PathBuf};

use super::answer::{self, TrustFiles};
use super::fold::{self, FoldError};
use super::session;
use super::types::{
    Answer, Class, Credential, Event, EventKind, Folded, Invalid, MAX_EVENTS, MAX_NON_TERMINAL,
    MAX_OPEN_PER_RAISER, MAX_RECORD_BYTES, Question, State,
};
use crate::report::Refusal;
use crate::rundir::{self, RunDir, RunDirError, Wrote};
use crate::ulid;

/// Everything stored for one record, before the fold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// `question.json`.
    pub question: Question,
    /// `answer.json`, when one exists.
    pub answer: Option<Answer>,
    /// The event files in ULID order.
    pub events: Vec<Event>,
}

/// The records of a queue and what the read left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    /// Sound records, sorted by id.
    pub records: Vec<Stored>,
    /// One line per record left out, naming it and saying why.
    pub notes: Vec<String>,
}

/// Why the store refused or failed an operation.
#[derive(Debug)]
pub enum StoreError {
    /// A name, record or cap the store will not accept.
    Refused(String),
    /// The run directory failed.
    Run(RunDirError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) => f.write_str(why),
            Self::Run(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<RunDirError> for StoreError {
    fn from(error: RunDirError) -> Self {
        Self::Run(error)
    }
}

impl From<Invalid> for StoreError {
    fn from(error: Invalid) -> Self {
        Self::Refused(error.0)
    }
}

impl From<FoldError> for StoreError {
    fn from(error: FoldError) -> Self {
        Self::Refused(error.0)
    }
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        let fix = match error {
            StoreError::Refused(_) => "keep to the record grammar and the queue caps",
            StoreError::Run(_) => "check that the git common directory's hex/ is yours and private",
        };
        Self::new(error.to_string(), fix)
    }
}

fn refused<T>(why: String) -> Result<T, StoreError> {
    Err(StoreError::Refused(why))
}

/// Which file of a record a name stands for.
enum Slot<'a> {
    Question,
    Answer,
    /// An event; holds the `<ulid>.json` name.
    Event(&'a str),
}

fn slot(file: &str) -> Result<Slot<'_>, StoreError> {
    match file {
        "question.json" => Ok(Slot::Question),
        "answer.json" => Ok(Slot::Answer),
        _ => file
            .strip_prefix("events/")
            .filter(|name| {
                name.strip_suffix(".json")
                    .is_some_and(|stem| ulid::parse(stem).is_ok())
            })
            .map(Slot::Event)
            .ok_or_else(|| {
                StoreError::Refused(format!(
                    "{file:?} is not question.json, answer.json or events/<ulid>.json"
                ))
            }),
    }
}

fn same_id(dir: &str, found: &str) -> Result<(), StoreError> {
    if dir == found {
        Ok(())
    } else {
        refused(format!("the file names record {found}, not {dir}"))
    }
}

/// Refuses a question that would pass the queue's caps: 256 non-terminal
/// records, 32 open ones per raiser.
// shortcut: the count and the publish are not one step, so two writers racing at the cap can
// pass it by one; add a lock when more than one raiser writes at once.
fn check_caps(common_dir: &Path, question: &Question) -> Result<(), StoreError> {
    let Some(queue) = read_queue(common_dir)? else {
        return Ok(());
    };
    let others: Vec<Stored> = queue
        .records
        .into_iter()
        .filter(|stored| stored.question.id != question.id)
        .collect();
    let views = fold::fold_all(&others, &fold::now())?;
    let live = views.iter().filter(|view| !view.state.is_terminal());
    if live.count() >= MAX_NON_TERMINAL {
        return refused(format!(
            "the queue holds {MAX_NON_TERMINAL} non-terminal decisions, the most it may hold"
        ));
    }
    let open = views.iter().filter(|view| {
        view.question.raised_by == question.raised_by
            && matches!(view.state, State::Assumed | State::Parked)
    });
    if open.count() >= MAX_OPEN_PER_RAISER {
        return refused(format!(
            "{} holds {MAX_OPEN_PER_RAISER} open decisions, the most one raiser may hold",
            question.raised_by
        ));
    }
    Ok(())
}

/// Publishes `bytes` as `hex/queue/<id>/<file>`, where `file` is
/// `question.json`, `answer.json` or `events/<ulid>.json`. The bytes must
/// decode as that file and name record `id`; a new question must fit the
/// queue's caps. A published file is never overwritten.
///
/// # Errors
/// [`StoreError::Refused`] for a name, record or cap the store will not take;
/// [`StoreError::Run`] when the file exists or the run directory fails.
pub fn publish(common_dir: &Path, id: &str, file: &str, bytes: &[u8]) -> Result<Wrote, StoreError> {
    if !ulid::valid_record_id(id) {
        return refused(format!("{id:?} is not a record id"));
    }
    let slot = slot(file)?;
    match slot {
        Slot::Question => {
            let question = Question::decode(bytes)?;
            same_id(id, &question.id)?;
            check_caps(common_dir, &question)?;
        }
        Slot::Answer => same_id(id, &Answer::decode(bytes)?.decision)?,
        Slot::Event(_) => same_id(id, &Event::decode(bytes)?.decision)?,
    }
    let run = RunDir::open(common_dir, true)?;
    Ok(match slot {
        Slot::Event(name) => run.publish(&["queue", id, "events"], name, bytes)?,
        Slot::Question | Slot::Answer => run.publish(&["queue", id], file, bytes)?,
    })
}

/// Puts `bytes` in place of the `answer.json` of `old`'s record, which no
/// longer counts. `old` is kept whole as `answer.superseded-<ulid>.json`
/// first, so the record never loses an answer a human gave.
///
/// # Errors
/// [`StoreError::Refused`] for bytes that do not decode as an answer of the
/// record; [`StoreError::Run`] when a writer got there first or the run
/// directory fails.
pub fn supersede_answer(
    common_dir: &Path,
    old: &Answer,
    bytes: &[u8],
) -> Result<Wrote, StoreError> {
    let id = old.decision.as_str();
    if !ulid::valid_record_id(id) {
        return refused(format!("{id:?} is not a record id"));
    }
    same_id(id, &Answer::decode(bytes)?.decision)?;
    let run = RunDir::open(common_dir, true)?;
    let kept = format!("answer.superseded-{}.json", ulid::next());
    run.publish(&["queue", id], &kept, &old.encode()?)?;
    Ok(run.replace(&["queue", id], "answer.json", bytes)?)
}

/// Publishes `event` as the next event file of its record.
///
/// # Errors
/// [`StoreError::Refused`] when the record already holds 256 events or the
/// event is invalid; otherwise as [`publish`].
pub fn append_event(common_dir: &Path, event: &Event) -> Result<Wrote, StoreError> {
    let bytes = event.encode()?;
    let run = RunDir::open(common_dir, true)?;
    let dir = ["queue", event.decision.as_str(), "events"];
    let held = if run.exists(&dir)? {
        run.list(&dir)?.len()
    } else {
        0
    };
    if held >= MAX_EVENTS {
        return refused(format!(
            "{} holds {MAX_EVENTS} events, the most one record may hold",
            event.decision
        ));
    }
    publish(
        common_dir,
        &event.decision,
        &format!("events/{}.json", ulid::next()),
        &bytes,
    )
}

/// One record read from its directory; the error says which file was refused.
fn read_record(run: &RunDir, id: &str) -> Result<Stored, String> {
    if !ulid::valid_record_id(id) {
        return Err("not a record id".to_owned());
    }
    let dir = ["queue", id];
    let read = |dir: &[&str], name: &str| run.read(dir, name, MAX_RECORD_BYTES);
    let question = read(&dir, "question.json").map_err(|e| e.to_string())?;
    let question = Question::decode(&question).map_err(|e| e.to_string())?;
    same_id(id, &question.id).map_err(|e| e.to_string())?;
    let answer = match read(&dir, "answer.json") {
        Ok(bytes) => {
            let answer = Answer::decode(&bytes).map_err(|e| e.to_string())?;
            same_id(id, &answer.decision).map_err(|e| e.to_string())?;
            Some(answer)
        }
        Err(RunDirError::Missing(_)) => None,
        Err(error) => return Err(error.to_string()),
    };
    let dir = ["queue", id, "events"];
    let mut events = Vec::new();
    if run.exists(&dir).map_err(|e| e.to_string())? {
        for name in run.list(&dir).map_err(|e| e.to_string())? {
            let stem = name.strip_suffix(".json").unwrap_or(&name);
            ulid::parse(stem).map_err(|e| format!("event {name:?} is {e}"))?;
            let bytes = read(&dir, &name).map_err(|e| e.to_string())?;
            let event = Event::decode(&bytes).map_err(|e| e.to_string())?;
            same_id(id, &event.decision).map_err(|e| e.to_string())?;
            events.push(event);
        }
    }
    Ok(Stored {
        question,
        answer,
        events,
    })
}

/// Reads the queue, or `None` when `hex/queue/` does not exist. A `one_way`
/// answer that still decides its record is proved again against the current
/// user's trust file and pin: see [`read_queue_with`].
///
/// # Errors
/// [`StoreError::Run`] when the run directory or the queue directory cannot
/// be listed.
pub fn read_queue(common_dir: &Path) -> Result<Option<Queue>, StoreError> {
    read_queue_with(common_dir, TrustFiles::user().as_ref())
}

/// [`read_queue`] with the trust file and the pin given (`None` fails every
/// `signed` answer closed).
///
/// Every consumer of the fold reads through here, so the verdict the fold
/// trusts is derived at the moment a record would be released: for each
/// `typed` or `signed` answer on a `one_way` record that no `applied`,
/// `withdrawn` or `frozen` event has settled, `answer.witnessed` is
/// overwritten with the result of the turn-witness check or of `gate::verify`
/// in `stored` mode, whatever the file said. A settled record keeps its
/// answer as written: nothing is released by it. A witness swept after seven
/// days or a pin that went away therefore turns an unreleased answer back to
/// `parked` until the same words are typed again.
///
/// # Errors
/// [`StoreError::Run`] when the run directory or the queue directory cannot
/// be listed.
pub fn read_queue_with(
    common_dir: &Path,
    files: Option<&TrustFiles>,
) -> Result<Option<Queue>, StoreError> {
    let Some(mut queue) = read_files(common_dir)? else {
        return Ok(None);
    };
    let mut session_id: Option<Option<String>> = None;
    for stored in &mut queue.records {
        if !decided_by_answer(stored) {
            continue;
        }
        // The goal session is read once, and only when a record needs it; an unreadable one proves nothing.
        let goal = session_id.get_or_insert_with(|| {
            session::read(common_dir)
                .ok()
                .and_then(|session| session.session_id)
        });
        let held = answer::proves(common_dir, files, goal.as_deref(), stored);
        if let Some(answer) = stored.answer.as_mut() {
            answer.witnessed = Some(held);
        }
    }
    Ok(Some(queue))
}

/// True when the answer of `stored` is what separates `answered` from `parked`
/// on a `one_way` record: it has a `typed` or `signed` answer and no event
/// has settled the state ahead of it.
fn decided_by_answer(stored: &Stored) -> bool {
    stored
        .answer
        .as_ref()
        .is_some_and(|answer| matches!(answer.credential, Credential::Typed | Credential::Signed))
        && fold::effective_class(stored) == Class::OneWay
        && !stored.events.iter().any(|event| {
            matches!(
                event.kind,
                EventKind::Applied | EventKind::Withdrawn | EventKind::Frozen
            )
        })
}

/// The records of the queue as their files say.
fn read_files(common_dir: &Path) -> Result<Option<Queue>, StoreError> {
    let run = match RunDir::open(common_dir, false) {
        Ok(run) => run,
        Err(RunDirError::Missing(_)) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !run.exists(&["queue"])? {
        return Ok(None);
    }
    let mut queue = Queue::default();
    for id in run.list(&["queue"])? {
        match read_record(&run, &id) {
            Ok(stored) => queue.records.push(stored),
            Err(why) => queue.notes.push(format!("skipped {id:?}: {why}")),
        }
    }
    Ok(Some(queue))
}

/// Reads every sound record of the queue, sorted by id.
///
/// # Errors
/// As [`read_queue`].
pub fn read_all(common_dir: &Path) -> Result<Vec<Stored>, StoreError> {
    Ok(read_queue(common_dir)?.unwrap_or_default().records)
}

/// The queue a verb works on, with the common directory it came from.
///
/// A goal session with `queue: 1` and no `hex/queue/` is refused; without
/// that flag a missing queue is an empty one.
pub(crate) fn load(root: &Path) -> Result<(PathBuf, Queue), Refusal> {
    let common_dir = rundir::common_dir(root).map_err(StoreError::Run)?;
    let session = session::read(&common_dir).map_err(|error| {
        Refusal::new(error.to_string(), "repair or remove the goal session file")
    })?;
    match read_queue(&common_dir)? {
        Some(queue) => Ok((common_dir, queue)),
        None if session.queue_on() => Err(Refusal::new(
            "this goal session keeps a decision queue, but hex/queue/ does not exist",
            "restart the goal with `hex goal start`, which creates the queue directory",
        )),
        None => Ok((common_dir, Queue::default())),
    }
}

impl Queue {
    /// The folded view of the record `given` names: its whole id or its
    /// unique last 6 characters. Supersede is resolved across the queue.
    pub(crate) fn resolve(&self, given: &str, now: &str) -> Result<(&Stored, Folded), Refusal> {
        let hits: Vec<usize> = self
            .records
            .iter()
            .enumerate()
            .filter(|(_, stored)| {
                let id = stored.question.id.as_str();
                id == given || (given.len() == 6 && id.ends_with(given))
            })
            .map(|(at, _)| at)
            .collect();
        let at = match hits.as_slice() {
            [one] => *one,
            [] => {
                return Err(Refusal::new(
                    format!("no decision matches {given:?}"),
                    "list the ids with `hex queue list`",
                ));
            }
            many => {
                let ids: Vec<&str> = many
                    .iter()
                    .filter_map(|at| self.records.get(*at))
                    .map(|stored| stored.question.id.as_str())
                    .collect();
                return Err(Refusal::new(
                    format!(
                        "{given:?} matches {} decisions: {}",
                        many.len(),
                        ids.join(", ")
                    ),
                    "give the whole id",
                ));
            }
        };
        let views = fold::fold_all(&self.records, now)?;
        views
            .into_iter()
            .nth(at)
            .zip(self.records.get(at))
            .map(|(view, stored)| (stored, view))
            .ok_or_else(|| Refusal::new("the decision vanished while it was read", "run it again"))
    }
}
