//! The track report file: a fixed-order `Key: value` header, a `---` line and
//! a body of at most 60 lines.

use std::fmt;
use std::path::Path;

use jiff::Timestamp;
use serde_json::{Map, Value};

use crate::rundir::{self, RunDir, RunDirError};

/// The header keys in file order.
pub const KEYS: [&str; 15] = [
    "Track",
    "Goal",
    "Plan",
    "Mode",
    "Branch",
    "Agent",
    "Generation",
    "State",
    "Width",
    "Workers live",
    "Last step",
    "Next action",
    "Waiting on",
    "Decisions",
    "Updated",
];

/// Every state a report may hold.
pub const STATES: [&str; 7] = [
    "planning", "running", "waiting", "parked", "blocked", "done", "failed",
];

/// The most lines a report body holds.
pub const BODY_MAX_LINES: usize = 60;

/// The longest value of one header field, in bytes.
pub const FIELD_MAX: usize = 2000;

/// The most bytes a report body holds: 60 lines of 1,500 bytes.
pub const BODY_MAX_BYTES: usize = 90_000;

/// The most bytes a report file holds: 15 header fields at their caps plus a
/// full body fit below it.
pub const REPORT_MAX_BYTES: usize = 128 * 1024;

/// A `running` or `waiting` report older than this many seconds is stale.
const STALE_AFTER_SECS: i64 = 30 * 60;

/// The directory of a goal's reports, below the `hex` directory.
pub(crate) const DIR: &str = "tracks";

/// The header of a track report, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// The track id.
    pub track: String,
    /// The goal file, `<goals home>/<slug>.md`.
    pub goal: String,
    /// The plan file.
    pub plan: String,
    /// The mode the track runs.
    pub mode: String,
    /// The track's branch.
    pub branch: String,
    /// The agent id of the current generation.
    pub agent: String,
    /// 1, plus 1 per respawn.
    pub generation: u32,
    /// `planning`, `running`, `waiting`, `parked`, `blocked`, `done` or `failed`.
    pub state: String,
    /// The worker width.
    pub width: u32,
    /// Workers the track reports live.
    pub workers_live: u32,
    /// The last step and its outcome.
    pub last_step: String,
    /// What the track does next.
    pub next_action: String,
    /// Workers the track waits on.
    pub waiting_on: String,
    /// Decisions it rests on, with their states.
    pub decisions: String,
    /// RFC 3339 UTC.
    pub updated: String,
}

impl Header {
    /// The header as `Key: value` pairs in file order.
    fn pairs(&self) -> [(&'static str, String); 15] {
        let [
            k0,
            k1,
            k2,
            k3,
            k4,
            k5,
            k6,
            k7,
            k8,
            k9,
            k10,
            k11,
            k12,
            k13,
            k14,
        ] = KEYS;
        [
            (k0, self.track.clone()),
            (k1, self.goal.clone()),
            (k2, self.plan.clone()),
            (k3, self.mode.clone()),
            (k4, self.branch.clone()),
            (k5, self.agent.clone()),
            (k6, self.generation.to_string()),
            (k7, self.state.clone()),
            (k8, self.width.to_string()),
            (k9, self.workers_live.to_string()),
            (k10, self.last_step.clone()),
            (k11, self.next_action.clone()),
            (k12, self.waiting_on.clone()),
            (k13, self.decisions.clone()),
            (k14, self.updated.clone()),
        ]
    }

    /// The header as a JSON object whose keys are the file keys in snake case,
    /// then `stale`.
    #[must_use]
    pub fn to_json(&self, stale: bool) -> Map<String, Value> {
        let mut out = Map::new();
        for (key, value) in self.pairs() {
            let json = match key {
                "Generation" | "Width" | "Workers live" => value
                    .parse::<u32>()
                    .map_or_else(|_| Value::from(value), Value::from),
                _ => Value::from(value),
            };
            out.insert(key.to_lowercase().replace(' ', "_"), json);
        }
        out.insert("stale".to_owned(), Value::Bool(stale));
        out
    }
}

/// A parsed report file: the header and the body after the `---` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The header.
    pub header: Header,
    /// The text after the `---` line, at most [`BODY_MAX_LINES`] lines.
    pub body: String,
}

impl Report {
    /// The file text: the header, a `---` line and the body.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        for (key, value) in self.header.pairs() {
            out.push_str(key);
            out.push_str(": ");
            out.push_str(&value);
            out.push('\n');
        }
        out.push_str("---\n");
        out.push_str(&self.body);
        if !self.body.is_empty() && !self.body.ends_with('\n') {
            out.push('\n');
        }
        out
    }
}

/// Why a report file's header is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed(pub String);

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Malformed {}

/// Why the reports of a goal cannot be read as headers.
#[derive(Debug)]
pub enum ReadError {
    /// A run-file failure: a bad goal slug, a symlink, an operating-system error.
    Run(RunDirError),
    /// A report whose header is malformed.
    Malformed {
        /// The track whose file it is.
        track: String,
        /// What is wrong with it.
        why: Malformed,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run(error) => fmt::Display::fmt(error, f),
            Self::Malformed { track, why } => write!(f, "the report of track {track} is {why}"),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Run(error) => Some(error),
            Self::Malformed { why, .. } => Some(why),
        }
    }
}

/// One report file of a goal: the track it is named for and what it parsed to.
#[derive(Debug)]
pub struct Entry {
    /// The file name without `.md`.
    pub track: String,
    /// The parsed report, or why the file is malformed.
    pub parsed: Result<Report, Malformed>,
}

fn bad<T>(why: impl Into<String>) -> Result<T, Malformed> {
    Err(Malformed(why.into()))
}

fn field_u32(key: &str, value: &str) -> Result<u32, Malformed> {
    value
        .parse::<u32>()
        .or_else(|_| bad(format!("{key} is not a whole number: {value:?}")))
}

/// Parses a report file's text: the 15 keys in order, `---`, a body of at
/// most [`BODY_MAX_LINES`] lines.
///
/// # Errors
/// [`Malformed`] when a key is missing or out of order, a value is empty, has
/// a control character or is not the type its key holds, `---` is absent, or
/// the body is too long.
pub fn parse(text: &str) -> Result<Report, Malformed> {
    let mut rest = text;
    let mut values: Vec<&str> = Vec::with_capacity(KEYS.len());
    for key in KEYS {
        let (line, tail) = rest.split_once('\n').unwrap_or((rest, ""));
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(value) = line
            .strip_prefix(key)
            .and_then(|after| after.strip_prefix(':'))
        else {
            return bad(format!(
                "expected the line `{key}: <value>`, found {line:?}"
            ));
        };
        let value = value.trim();
        if value.is_empty() {
            return bad(format!("{key} is empty; an empty value reads `none`"));
        }
        if value.chars().any(char::is_control) {
            return bad(format!("{key} holds a control character"));
        }
        values.push(value);
        rest = tail;
    }
    let (sep, body) = rest.split_once('\n').unwrap_or((rest, ""));
    if sep.strip_suffix('\r').unwrap_or(sep) != "---" {
        return bad("the line after the header is not `---`");
    }
    if body.lines().count() > BODY_MAX_LINES {
        return bad(format!("the body is longer than {BODY_MAX_LINES} lines"));
    }
    let &[
        track,
        goal,
        plan,
        mode,
        branch,
        agent,
        generation,
        state,
        width,
        workers_live,
        last_step,
        next_action,
        waiting_on,
        decisions,
        updated,
    ] = values.as_slice()
    else {
        return bad("the header does not hold 15 keys");
    };
    if !rundir::valid_id(track) {
        return bad(format!("Track is not a track id: {track:?}"));
    }
    let generation = field_u32("Generation", generation)?;
    if generation == 0 {
        return bad("Generation starts at 1");
    }
    if !STATES.contains(&state) {
        return bad(format!(
            "State is not one of {}: {state:?}",
            STATES.join(", ")
        ));
    }
    if updated.parse::<Timestamp>().is_err() {
        return bad(format!("Updated is not an RFC 3339 timestamp: {updated:?}"));
    }
    Ok(Report {
        header: Header {
            track: track.to_owned(),
            goal: goal.to_owned(),
            plan: plan.to_owned(),
            mode: mode.to_owned(),
            branch: branch.to_owned(),
            agent: agent.to_owned(),
            generation,
            state: state.to_owned(),
            width: field_u32("Width", width)?,
            workers_live: field_u32("Workers live", workers_live)?,
            last_step: last_step.to_owned(),
            next_action: next_action.to_owned(),
            waiting_on: waiting_on.to_owned(),
            decisions: decisions.to_owned(),
            updated: updated.to_owned(),
        },
        body: body.to_owned(),
    })
}

/// Parses the header of a report file's text.
///
/// # Errors
/// [`Malformed`] as [`parse`].
pub fn parse_header(text: &str) -> Result<Header, Malformed> {
    parse(text).map(|report| report.header)
}

/// True when the report is `running` or `waiting` and its `Updated` is more
/// than 30 minutes before `now`, or cannot be read as a time.
#[must_use]
pub fn is_stale(header: &Header, now: Timestamp) -> bool {
    matches!(header.state.as_str(), "running" | "waiting")
        && header
            .updated
            .parse::<Timestamp>()
            .ok()
            .is_none_or(|updated| now.as_second() - updated.as_second() > STALE_AFTER_SECS)
}

/// The current time cut to whole seconds, the resolution of `Updated`.
#[must_use]
pub(crate) fn now() -> Timestamp {
    let now = Timestamp::now();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}

/// The report files of `goal` under `<common_dir>/hex/tracks/<goal>/`, sorted
/// by track id. A goal with no directory has none.
///
/// A file that cannot be read safely (a symlink, a loose mode, too large) or
/// that is not valid UTF-8 comes back as a malformed entry, so one bad file
/// never hides the others.
///
/// # Errors
/// [`RunDirError::BadId`] for a bad goal slug, or an operating-system failure.
pub fn read_entries(common_dir: &Path, goal: &str) -> Result<Vec<Entry>, RunDirError> {
    rundir::check_id(goal)?;
    let run = match RunDir::open(common_dir, false) {
        Ok(run) => run,
        Err(RunDirError::Missing(_)) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let names = match run.list(&[DIR, goal]) {
        Ok(names) => names,
        Err(RunDirError::Missing(_)) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = Vec::new();
    for name in names {
        let Some(track) = name.strip_suffix(".md") else {
            continue;
        };
        let parsed = match run.read(&[DIR, goal], &name, REPORT_MAX_BYTES) {
            Ok(bytes) => parse_file(track, &bytes),
            // Removed between the listing and the read.
            Err(RunDirError::Missing(_)) => continue,
            Err(error @ (RunDirError::Unsafe { .. } | RunDirError::TooLarge { .. })) => {
                bad(error.to_string())
            }
            Err(error) => return Err(error),
        };
        entries.push(Entry {
            track: track.to_owned(),
            parsed,
        });
    }
    Ok(entries)
}

/// Parses the bytes of the file named for `track`; the header must name the same track.
pub(super) fn parse_file(track: &str, bytes: &[u8]) -> Result<Report, Malformed> {
    let text = std::str::from_utf8(bytes).or_else(|_| bad("the file is not UTF-8"))?;
    let report = parse(text)?;
    if report.header.track != track {
        return bad(format!(
            "Track is {:?} in the file of track {track}",
            report.header.track
        ));
    }
    Ok(report)
}

/// Reads the report headers of `goal` under `<common_dir>/hex/tracks/`, sorted
/// by track id.
///
/// # Errors
/// [`ReadError::Run`] as [`read_entries`]; [`ReadError::Malformed`] for the
/// first report whose header is malformed.
pub fn read_all(common_dir: &Path, goal: &str) -> Result<Vec<Header>, ReadError> {
    read_entries(common_dir, goal)
        .map_err(ReadError::Run)?
        .into_iter()
        .map(|entry| {
            entry
                .parsed
                .map(|report| report.header)
                .map_err(|why| ReadError::Malformed {
                    track: entry.track,
                    why,
                })
        })
        .collect()
}

/// Every state `from` may report as its next, `from` itself included for a
/// live state (a report that only updates fields).
#[must_use]
pub fn next_states(from: &str) -> &'static [&'static str] {
    match from {
        "planning" => &["planning", "running", "blocked", "failed"],
        "running" => &["running", "waiting", "parked", "blocked", "done", "failed"],
        "waiting" => &["waiting", "running", "parked", "blocked", "failed"],
        "parked" => &["parked", "running", "blocked", "failed"],
        "blocked" => &["blocked", "running", "done", "failed"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Header {
        Header {
            track: "T6".to_owned(),
            goal: "g".to_owned(),
            plan: ".agents/plans/p.md".to_owned(),
            mode: "/hex-execute".to_owned(),
            branch: "hex/g--t6".to_owned(),
            agent: "a7f3".to_owned(),
            generation: 2,
            state: "waiting".to_owned(),
            width: 3,
            workers_live: 2,
            last_step: "p/s-2 committed 1a2b3c4".to_owned(),
            next_action: "merge".to_owned(),
            waiting_on: "none".to_owned(),
            decisions: "none".to_owned(),
            updated: "2026-12-05T14:03:00Z".to_owned(),
        }
    }

    #[test]
    fn a_rendered_report_parses_back_to_itself() {
        let report = Report {
            header: sample(),
            body: "line one\nline two\n".to_owned(),
        };
        let text = report.render();
        assert!(text.starts_with("Track: T6\nGoal: g\nPlan: "));
        assert!(text.contains("\nWorkers live: 2\n"));
        assert_eq!(parse(&text), Ok(report));
    }

    #[test]
    fn json_keys_follow_the_file_keys() {
        let json = sample().to_json(false);
        let keys: Vec<&str> = json.keys().map(String::as_str).collect();
        let expected: Vec<String> = KEYS
            .iter()
            .map(|key| key.to_lowercase().replace(' ', "_"))
            .chain(["stale".to_owned()])
            .collect();
        assert_eq!(keys, expected);
        assert_eq!(json.get("generation"), Some(&Value::from(2)));
    }

    #[test]
    fn staleness_is_thirty_minutes_on_a_live_state_only() {
        let now: Timestamp = "2026-12-05T15:00:00Z".parse().expect("time");
        let at = |state: &str, updated: &str| Header {
            state: state.to_owned(),
            updated: updated.to_owned(),
            ..sample()
        };
        assert!(!is_stale(&at("running", "2026-12-05T14:30:00Z"), now));
        assert!(is_stale(&at("running", "2026-12-05T14:29:59Z"), now));
        assert!(is_stale(&at("waiting", "2026-12-05T13:00:00Z"), now));
        for state in ["planning", "parked", "blocked", "done", "failed"] {
            assert!(
                !is_stale(&at(state, "2026-12-05T13:00:00Z"), now),
                "{state}"
            );
        }
        assert!(!is_stale(&at("running", "2026-12-05T15:10:00Z"), now));
    }

    #[test]
    fn a_header_that_breaks_a_rule_is_malformed() {
        let good = Report {
            header: sample(),
            body: String::new(),
        }
        .render();
        for (name, text) in [
            ("swapped keys", good.replace("Goal: g\nPlan:", "Plan:")),
            ("empty value", good.replace("Mode: /hex-execute", "Mode:")),
            (
                "generation 0",
                good.replace("Generation: 2", "Generation: 0"),
            ),
            ("bad state", good.replace("State: waiting", "State: stuck")),
            (
                "bad time",
                good.replace("2026-12-05T14:03:00Z", "yesterday"),
            ),
            ("no separator", good.replace("---\n", "")),
            ("bad width", good.replace("Width: 3", "Width: many")),
            ("bad track", good.replace("Track: T6", "Track: T 6")),
        ] {
            assert!(parse(&text).is_err(), "{name}");
        }
        assert!(parse("").is_err());
    }

    #[test]
    fn a_body_of_sixty_lines_parses_and_sixty_one_does_not() {
        let mut report = Report {
            header: sample(),
            body: "x\n".repeat(60),
        };
        assert!(parse(&report.render()).is_ok());
        report.body = "x\n".repeat(61);
        assert!(parse(&report.render()).is_err());
    }

    #[test]
    fn a_terminal_state_has_no_next_state() {
        assert_eq!(next_states("done"), &[] as &[&str]);
        assert_eq!(next_states("failed"), &[] as &[&str]);
        assert!(!next_states("planning").contains(&"done"));
    }
}
