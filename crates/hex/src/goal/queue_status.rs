//! What `goal status` adds for a queue session and the spend report of `goal status` and `goal check`.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::file::header;
use super::session::{Session, is_one};
use crate::py::re;
use crate::queue::fold;
use crate::queue::ledger::{HeldStep, withheld_without};
use crate::queue::session;
use crate::queue::store::{StoreError, read_queue};
use crate::queue::types::{Class, Credential, Folded, State};
use crate::report::Refusal;
use crate::rundir;
use crate::spend::reading;
use crate::track::report::{Entry, STATES, is_stale, now, read_entries};

const NOT_MEASURED: &str = "not measured";

static CAP_RE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^\s*(\d+(?:\.\d+)?)\s*(%(?:\s*five-hour)?|usd)\s*$"));

/// The goal session's own `Spend cap:` snapshot, else the goal file's header.
fn cap_of(session: Option<&Session>, text: Option<&str>) -> Option<String> {
    session
        .and_then(|s| s.get("spend_cap"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| text.and_then(|t| header(t, "Spend cap")))
}

/// True when the session keeps a decision queue.
pub(super) fn queue_on(session: &Session) -> bool {
    is_one(session.get("queue"))
}

/// The git common directory of the worktree `top`.
fn common_dir(top: &Path) -> Result<std::path::PathBuf, Refusal> {
    rundir::common_dir(top).map_err(|error| StoreError::Run(error).into())
}

/// What `goal status` and `goal check` report as `spend`.
pub(super) struct Spend {
    cap: Option<String>,
    reading: Option<f64>,
    reached: bool,
    at: Option<String>,
    /// The cap names neither a percentage nor USD, so it can never be reached.
    unparsed: bool,
}

impl Spend {
    /// The number a cap is measured against: the cost for a USD cap, else the five-hour share.
    fn figure(cap: Option<&str>, five_hour_pct: Option<f64>, cost_usd: Option<f64>) -> Option<f64> {
        match cap.and_then(|c| CAP_RE.captures(c)) {
            Some(parts) if parts[2].eq_ignore_ascii_case("usd") => cost_usd,
            Some(_) => five_hour_pct,
            None if cap.is_some() => None,
            None => five_hour_pct.or(cost_usd),
        }
    }

    /// The report for `session` (its id names the spend file), `None` when neither a cap
    /// nor a queue session asks for one.
    pub(super) fn of(
        top: &Path,
        session: Option<&Session>,
        text: Option<&str>,
    ) -> Result<Option<Self>, Refusal> {
        let cap = cap_of(session, text);
        if cap.is_none() && !session.is_some_and(queue_on) {
            return Ok(None);
        }
        let id = session
            .and_then(|s| s.get("session_id"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        // The file is advisory: one that is missing or unreadable is no reading.
        let seen = reading(&common_dir(top)?, id).ok().flatten();
        let fresh = seen.as_ref().filter(|r| !r.is_stale());
        let figure = fresh.and_then(|r| Self::figure(cap.as_deref(), r.five_hour_pct, r.cost_usd));
        let limit = cap
            .as_deref()
            .and_then(|c| CAP_RE.captures(c))
            .and_then(|parts| parts[1].parse::<f64>().ok());
        Ok(Some(Self {
            reached: figure.zip(limit).is_some_and(|(have, cap)| have >= cap),
            reading: figure,
            at: seen.map(|r| r.at),
            unparsed: cap.as_deref().is_some_and(|c| !CAP_RE.is_match(c)),
            cap,
        }))
    }

    /// The reading, or `not measured`.
    fn shown(&self) -> String {
        self.reading
            .map_or_else(|| NOT_MEASURED.to_owned(), |r| r.to_string())
    }

    /// `{cap, reading, reached, at}`, plus `cap_unparsed` when the cap cannot be read.
    pub(super) fn to_json(&self) -> Value {
        let mut out = Map::new();
        out.insert("cap".to_owned(), json!(self.cap));
        out.insert(
            "reading".to_owned(),
            self.reading
                .map_or_else(|| json!(NOT_MEASURED), |r| json!(r)),
        );
        out.insert("reached".to_owned(), json!(self.reached));
        out.insert("at".to_owned(), json!(self.at));
        if self.unparsed {
            out.insert("cap_unparsed".to_owned(), json!(true));
        }
        Value::Object(out)
    }

    /// The `spend:` text line.
    pub(super) fn line(&self) -> String {
        let cap = match (&self.cap, self.reached) {
            _ if self.unparsed => format!(
                " (cap {}, unparsed)",
                self.cap.as_deref().unwrap_or_default()
            ),
            (Some(cap), true) => format!(" (cap {cap}, reached)"),
            (Some(cap), false) => format!(" (cap {cap})"),
            (None, _) => String::new(),
        };
        format!("spend: {}{cap}", self.shown())
    }
}

/// The decision counts of the first line.
#[derive(Default)]
struct Decisions {
    open: usize,
    one_way: usize,
    typed_one_way: usize,
    due: usize,
    overdue: usize,
}

impl Decisions {
    fn of(folded: &[Folded]) -> Self {
        let mut out = Self::default();
        for record in folded {
            let one_way = record.question.class == Class::OneWay;
            if matches!(record.state, State::Assumed | State::Parked) {
                out.open += 1;
                out.one_way += usize::from(one_way);
            }
            out.due += usize::from(matches!(record.state, State::Answered | State::Frozen));
            out.overdue += usize::from(record.overdue);
            let typed = record
                .answer
                .as_ref()
                .is_some_and(|a| a.credential == Credential::Typed);
            let live = !matches!(record.state, State::Withdrawn | State::Superseded);
            out.typed_one_way += usize::from(one_way && typed && live);
        }
        out
    }

    fn to_json(&self) -> Value {
        json!({
            "open": self.open,
            "one_way": self.one_way,
            "typed_one_way": self.typed_one_way,
            "due": self.due,
            "overdue": self.overdue,
        })
    }
}

/// Tracks per state, `stale` replacing `running` and `waiting`, and the workers they report live.
struct Tracks {
    counts: Vec<(&'static str, usize)>,
    workers: u64,
}

impl Tracks {
    fn of(entries: &[Entry]) -> Self {
        let mut counts: Vec<(&'static str, usize)> = STATES.iter().map(|s| (*s, 0)).collect();
        counts.push(("stale", 0));
        let mut workers = 0;
        let at = now();
        for entry in entries {
            let state = match &entry.parsed {
                Ok(report) => {
                    workers += u64::from(report.header.workers_live);
                    if is_stale(&report.header, at) {
                        "stale"
                    } else {
                        report.header.state.as_str()
                    }
                }
                Err(_) => "stale",
            };
            if let Some((_, n)) = counts.iter_mut().find(|(name, _)| *name == state) {
                *n += 1;
            }
        }
        Self { counts, workers }
    }

    /// `<n> <state>` per state that has a track, or `none`.
    fn segment(&self) -> String {
        let parts: Vec<String> = self
            .counts
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(state, n)| format!("{n} {state}"))
            .collect();
        if parts.is_empty() {
            "none".to_owned()
        } else {
            parts.join(", ")
        }
    }

    fn to_json(&self) -> Value {
        Value::Object(
            self.counts
                .iter()
                .map(|(state, n)| ((*state).to_owned(), json!(n)))
                .collect::<Map<String, Value>>(),
        )
    }
}

/// The queue, the held steps and the tracks of a queue session.
pub(super) struct Standing {
    decisions: Decisions,
    parked: Vec<HeldStep>,
    tracks: Tracks,
}

impl Standing {
    /// Reads the queue and the reports of `goal_file`'s tracks, as of now.
    pub(super) fn read(top: &Path, goal_file: &str) -> Result<Self, Refusal> {
        let common = common_dir(top)?;
        let records = read_queue(&common)
            .map_err(Refusal::from)?
            .unwrap_or_default()
            .records;
        // The reported loop leaves the other live ones out; without a live session of
        // its own it leaves out nothing (`adr_0036` C-3606).
        let mine = session::slots(&common)
            .into_iter()
            .filter_map(|slot| slot.session.ok())
            .find(|s| s.live() && s.goal_file.as_deref() == Some(goal_file));
        let hidden = session::other_goals(&common, mine.as_ref());
        let mut folded = fold::fold_all(&records, &fold::now())?;
        folded.retain(|record| !hidden.contains(&record.question.goal));
        let mut parked = withheld_without(top, &common, &hidden)?.steps;
        parked.sort_by(|a, b| (&a.step, &a.decision).cmp(&(&b.step, &b.decision)));
        let slug = Path::new(goal_file)
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let entries =
            read_entries(&common, &slug).map_err(|e| Refusal::from(StoreError::Run(e)))?;
        Ok(Self {
            decisions: Decisions::of(&folded),
            parked,
            tracks: Tracks::of(&entries),
        })
    }

    /// The first line of `goal status`.
    pub(super) fn line(&self, spend: &Spend) -> String {
        let d = &self.decisions;
        format!(
            "decisions: {} open ({} one-way, {} typed one-way), {} due, {} overdue · steps parked: {} · tracks: {} · workers reported live: {} · spend: {}",
            d.open,
            d.one_way,
            d.typed_one_way,
            d.due,
            d.overdue,
            self.parked.len(),
            self.tracks.segment(),
            self.tracks.workers,
            spend.shown(),
        )
    }

    /// The keys `goal status` adds to its envelope.
    pub(super) fn keys(&self) -> [(&'static str, Value); 4] {
        let parked = self
            .parked
            .iter()
            .map(|h| json!({"step": h.step, "decision": h.decision}))
            .collect();
        [
            ("queue", self.decisions.to_json()),
            ("parked_steps", Value::Array(parked)),
            ("tracks", self.tracks.to_json()),
            ("workers_reported", json!(self.tracks.workers)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cap_is_measured_against_its_own_figure() {
        let figure = Spend::figure;
        assert_eq!(
            figure(Some("80% five-hour"), Some(81.0), Some(5.0)),
            Some(81.0)
        );
        assert_eq!(figure(Some("80%"), Some(81.0), Some(5.0)), Some(81.0));
        assert_eq!(figure(Some("5 USD"), Some(81.0), Some(5.5)), Some(5.5));
        assert_eq!(figure(Some("5 usd"), None, None), None);
        assert_eq!(figure(Some("plenty"), Some(81.0), Some(5.5)), None);
        assert_eq!(figure(None, None, Some(5.5)), Some(5.5));
    }
}
