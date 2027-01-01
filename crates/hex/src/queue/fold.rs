//! The folded state of a record: the question, its answer and its events in
//! ULID order, the first matching state row winning.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::store::Stored;
use super::types::{Answer, Blocks, Class, Credential, Event, EventKind, Folded, Question, State};
use crate::report::Refusal;

/// A timestamp that is not RFC 3339.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldError(pub String);

impl fmt::Display for FoldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FoldError {}

impl From<FoldError> for Refusal {
    fn from(error: FoldError) -> Self {
        Self::new(error.0, "write every timestamp as RFC 3339 UTC")
    }
}

/// The note a fold leaves for an answer it ignores.
const REJECTED: &str = "rejected_answer: a one_way record counts only typed words with a quote, or a signed answer whose envelope verifies";

/// The note a fold leaves for a typed `one_way` answer the turn witness refuses.
const NOT_WITNESSED: &str = "rejected_answer: not_witnessed: a typed one_way answer is refused when turns were recorded and none holds its quote";

/// The note a fold leaves for a signed `one_way` answer whose envelope did not verify.
const NOT_VERIFIED: &str = "rejected_answer: a signed one_way answer counts only when its stored envelope verifies against the pin";

/// The current time as RFC 3339 UTC, to the second.
#[must_use]
pub fn now() -> String {
    let now = jiff::Timestamp::now();
    // The clock's second is always in range; the fallback keeps the sub-second form rather than failing a read.
    jiff::Timestamp::from_second(now.as_second())
        .unwrap_or(now)
        .to_string()
}

fn timestamp(field: &str, text: &str) -> Result<jiff::Timestamp, FoldError> {
    text.parse()
        .map_err(|_| FoldError(format!("{field} {text:?} is not an RFC 3339 timestamp")))
}

/// The class the fold acts on: `one_way` is sticky, so a `reclassified`
/// event to `one_way` raises a `two_way` record and nothing lowers one.
pub(super) fn effective_class(stored: &Stored) -> Class {
    let raised = stored.events.iter().any(|event| {
        event.kind == EventKind::Reclassified
            && event.data.get("to").and_then(serde_json::Value::as_str) == Some("one_way")
    });
    stored
        .question
        .class
        .max(if raised { Class::OneWay } else { Class::TwoWay })
}

/// What the run last did with the record: [`State::Assumed`] when the last
/// run event is `proceeded` on a `two_way` record, else [`State::Parked`].
#[must_use]
pub fn run_state(events: &[Event], class: Class) -> State {
    let last = events
        .iter()
        .rev()
        .find(|event| matches!(event.kind, EventKind::Proceeded | EventKind::Parked));
    match last {
        Some(event) if event.kind == EventKind::Proceeded && class == Class::TwoWay => {
            State::Assumed
        }
        _ => State::Parked,
    }
}

/// Why `answer` does not count on a record of `class`, or `None` when it does.
fn rejection(answer: &Answer, class: Class) -> Option<&'static str> {
    if class != Class::OneWay {
        return None;
    }
    let words = answer
        .quote
        .as_deref()
        .is_some_and(|q| !q.trim().is_empty());
    // The fold does no I/O, so `witnessed` is the verdict the reader derived: `read_queue_with`
    // overwrites it from the witness files or the envelope on every read, so the file's own value
    // never reaches here. A caller that builds a `Stored` itself owns that verdict.
    match answer.credential {
        // `Some(false)` counts: accepted without a witnessed turn.
        Credential::Typed if words => answer.witnessed.is_none().then_some(NOT_WITNESSED),
        Credential::Signed => (answer.witnessed != Some(true)).then_some(NOT_VERIFIED),
        _ => Some(REJECTED),
    }
}

/// Folds `stored` as of `now` (RFC 3339 UTC); `now` decides the `overdue`
/// flag. A record another one supersedes stays unsuperseded here; [`fold_all`]
/// knows the whole queue.
///
/// # Errors
/// [`FoldError`] when `now` or `expires_at` is not an RFC 3339 timestamp.
pub fn fold(stored: &Stored, now: &str) -> Result<Folded, FoldError> {
    let now = timestamp("now", now)?;
    let expires = timestamp("expires_at", &stored.question.expires_at)?;
    let class = effective_class(stored);
    let mut notes = Vec::new();
    let answer = stored.answer.as_ref().and_then(|answer| {
        if let Some(why) = rejection(answer, class) {
            notes.push(why.to_owned());
            None
        } else {
            Some(answer.clone())
        }
    });
    let has = |kind| stored.events.iter().any(|event| event.kind == kind);
    let state = if has(EventKind::Withdrawn) {
        State::Withdrawn
    } else if has(EventKind::Applied) {
        State::Applied
    } else if has(EventKind::Frozen) {
        State::Frozen
    } else if answer.is_some() {
        State::Answered
    } else {
        run_state(&stored.events, class)
    };
    let mut question = stored.question.clone();
    question.class = class;
    Ok(Folded {
        question,
        state,
        overdue: !state.is_terminal() && now > expires,
        answer,
        proposals: stored
            .events
            .iter()
            .filter(|event| event.kind == EventKind::Proposal)
            .cloned()
            .collect(),
        events: stored.events.clone(),
        ledger: Vec::new(),
        notes,
    })
}

/// Adds the entries of `from` that `into` lacks.
fn union(into: &mut Vec<String>, from: &[String]) {
    for item in from {
        if !into.contains(item) {
            into.push(item.clone());
        }
    }
}

/// `blocks` of `question` plus those of every record it supersedes, directly
/// or through a chain; a cycle stops the walk.
fn inherited(question: &Question, by_id: &BTreeMap<&str, &Question>) -> Blocks {
    let mut blocks = question.blocks.clone();
    let mut seen = vec![question.id.as_str()];
    let mut next = question.supersedes.as_deref();
    while let Some(old) = next {
        if seen.contains(&old) {
            break;
        }
        seen.push(old);
        let Some(older) = by_id.get(old) else { break };
        union(&mut blocks.steps, &older.blocks.steps);
        union(&mut blocks.tracks, &older.blocks.tracks);
        union(&mut blocks.paths, &older.blocks.paths);
        union(&mut blocks.symbols, &older.blocks.symbols);
        next = older.supersedes.as_deref();
    }
    blocks
}

/// Folds every record of a queue, in the order given: [`fold`] plus the two
/// rules that span records. A record another names in `supersedes` is
/// `superseded` and no longer overdue, and a superseding record inherits the
/// `blocks` of the ones it replaces.
///
/// # Errors
/// [`FoldError`] as [`fold`].
pub fn fold_all(records: &[Stored], now: &str) -> Result<Vec<Folded>, FoldError> {
    let by_id: BTreeMap<&str, &Question> = records
        .iter()
        .map(|stored| (stored.question.id.as_str(), &stored.question))
        .collect();
    let replaced: BTreeSet<&str> = records
        .iter()
        .filter_map(|stored| {
            let old = stored.question.supersedes.as_deref();
            old.filter(|old| *old != stored.question.id)
        })
        .collect();
    records
        .iter()
        .map(|stored| {
            let mut view = fold(stored, now)?;
            view.question.blocks = inherited(&stored.question, &by_id);
            if replaced.contains(stored.question.id.as_str()) {
                view.state = State::Superseded;
                view.overdue = false;
            }
            Ok(view)
        })
        .collect()
}
