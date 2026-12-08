//! The three track verbs over the report files.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value};

use super::report::{
    self, BODY_MAX_BYTES, BODY_MAX_LINES, DIR, FIELD_MAX, Malformed, REPORT_MAX_BYTES, Report,
    STATES,
};
use super::{ListArgs, OpenArgs, ReportArgs};
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::report::Refusal;
use crate::rundir::{self, RunDir, RunDirError, Wrote};
use crate::state::homes::homes;
use crate::state::memory::find_memory;

/// What the report file of a track holds.
enum Existing {
    Missing,
    Valid(Box<Report>),
    /// The file is there but is no report; `generation` is the `Generation:`
    /// line when one can still be read from it.
    Broken {
        why: Malformed,
        generation: Option<u32>,
    },
}

fn run_failure(error: &RunDirError) -> Refusal {
    let fix = match error {
        RunDirError::BadId(_) => "use 1 to 64 characters from A-Z, a-z, 0-9, _ and -",
        RunDirError::Unsafe { .. } => {
            "replace it with a regular file you own, mode 600, with one link, or move it out of .git/hex"
        }
        RunDirError::TooLarge { .. } => "move the file out of .git/hex, then run the command again",
        RunDirError::Io { .. } => "check the path's permissions and the free disk space",
        RunDirError::NoCommonDir(_) | RunDirError::Missing(_) | RunDirError::Exists(_) => {
            "run hex inside the repository, or pass --root, then run the command again"
        }
    };
    Refusal::new(error.to_string(), fix)
}

fn common_dir(ctx: &Ctx) -> Result<std::path::PathBuf, Refusal> {
    rundir::common_dir(ctx.root()).map_err(|error| run_failure(&error))
}

fn id<'a>(what: &str, value: &'a str) -> Result<&'a str, Refusal> {
    rundir::check_id(value).map_err(|_| {
        Refusal::new(
            format!("{what} {value:?} is not an id"),
            "use 1 to 64 characters from A-Z, a-z, 0-9, _ and -",
        )
    })
}

/// A header value on one line: trimmed, `none` when empty.
fn clean(flag: &str, value: &str) -> Result<String, Refusal> {
    let value = value.trim();
    if value.chars().any(char::is_control) {
        return Err(Refusal::new(
            format!("{flag} holds a control character or a line break"),
            "write the value on one line",
        ));
    }
    if value.len() > FIELD_MAX {
        return Err(Refusal::new(
            format!("{flag} is longer than {FIELD_MAX} bytes"),
            "shorten the value and put the detail in --body-file",
        ));
    }
    Ok(if value.is_empty() { "none" } else { value }.to_owned())
}

/// The goal file of `slug`: `<goals home>/<slug>.md`, the home from the
/// project's pointers, else the default.
fn goal_file(root: &Path, slug: &str) -> String {
    let homes = homes(find_memory(root).as_deref());
    format!("{}/{slug}.md", homes.goals.path)
}

fn file_name(track: &str) -> String {
    format!("{track}.md")
}

/// The `Generation:` line of a file whose header does not parse.
fn salvage_generation(text: &str) -> Option<u32> {
    text.lines()
        .take(report::KEYS.len() + 1)
        .find_map(|line| line.strip_prefix("Generation:"))
        .and_then(|value| value.trim().parse::<u32>().ok())
        .filter(|generation| *generation > 0)
}

fn load(run: &RunDir, goal: &str, track: &str) -> Result<Existing, Refusal> {
    let bytes = match run.read(&[DIR, goal], &file_name(track), REPORT_MAX_BYTES) {
        Ok(bytes) => bytes,
        Err(RunDirError::Missing(_)) => return Ok(Existing::Missing),
        Err(error) => return Err(run_failure(&error)),
    };
    Ok(match report::parse_file(track, &bytes) {
        Ok(report) => Existing::Valid(Box::new(report)),
        Err(why) => Existing::Broken {
            why,
            generation: salvage_generation(&String::from_utf8_lossy(&bytes)),
        },
    })
}

fn write_failure(error: &RunDirError) -> Refusal {
    match error {
        RunDirError::Exists(_) => Refusal::new(
            "another writer changed the report first",
            "read the report again, then repeat the command if it still applies",
        ),
        other => run_failure(other),
    }
}

fn read_body(path: &Path) -> Result<String, Refusal> {
    let refuse = |why: String| {
        Refusal::new(
            format!("--body-file {}: {why}", path.display()),
            format!(
                "write a body of at most {BODY_MAX_LINES} lines to a regular file outside .git, then pass its path"
            ),
        )
    };
    // A FIFO or device would block the open, so the type is checked first.
    let meta = fs::metadata(path).map_err(|error| refuse(error.to_string()))?;
    if !meta.is_file() {
        return Err(refuse("not a regular file".to_owned()));
    }
    let file = File::open(path).map_err(|error| refuse(error.to_string()))?;
    let mut bytes = Vec::new();
    let cap = u64::try_from(BODY_MAX_BYTES)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    file.take(cap)
        .read_to_end(&mut bytes)
        .map_err(|error| refuse(error.to_string()))?;
    if bytes.len() > BODY_MAX_BYTES {
        return Err(refuse(format!("larger than {BODY_MAX_BYTES} bytes")));
    }
    let text = String::from_utf8(bytes).map_err(|_| refuse("not UTF-8".to_owned()))?;
    let lines = text.lines().count();
    if lines > BODY_MAX_LINES {
        return Err(refuse(format!(
            "{lines} lines, at most {BODY_MAX_LINES} fit a report"
        )));
    }
    Ok(text)
}

fn with_degraded(result: &mut Map<String, Value>, lines: &mut Vec<String>, wrote: &Wrote) {
    if let Some(note) = wrote.degraded {
        result.insert("degraded".to_owned(), Value::from(note));
        lines.push(format!("Note: {note}"));
    }
}

fn head(command: &str) -> Map<String, Value> {
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from(command));
    result
}

/// `hex track open`: creates the report, or starts the next generation.
pub(super) fn open(ctx: &Ctx, args: &OpenArgs) -> Outcome {
    try_open(ctx, args).unwrap_or_else(|refusal| refusal.outcome("track open"))
}

fn try_open(ctx: &Ctx, args: &OpenArgs) -> Result<Outcome, Refusal> {
    let goal = id("goal", &args.goal)?;
    let track = id("track", &args.track)?;
    let mode = clean("--mode", &args.mode)?;
    let plan = clean("--plan", &args.plan)?;
    let branch = clean("--branch", &args.branch)?;
    let agent = clean("--agent", &args.agent)?;
    let run = RunDir::open(&common_dir(ctx)?, true).map_err(|error| run_failure(&error))?;
    let previous = match load(&run, goal, track)? {
        Existing::Missing => None,
        Existing::Valid(report) => Some(report.header.generation),
        Existing::Broken {
            generation: Some(generation),
            ..
        } => Some(generation),
        Existing::Broken {
            why,
            generation: None,
        } => {
            return Err(Refusal::new(
                format!("the report of track {track} is malformed and holds no generation: {why}"),
                "move the file away outside .git, then open the track again",
            ));
        }
    };
    let generation = match previous {
        None => 1,
        Some(old) => old.checked_add(1).ok_or_else(|| {
            Refusal::new(
                format!("track {track} has no generation after {old}"),
                "report this as a defect in hex",
            )
        })?,
    };
    // A planning track starts in `planning`; any other mode starts running.
    let state = if mode == "/hex-plan" {
        "planning"
    } else {
        "running"
    };
    let none = || "none".to_owned();
    let report = Report {
        header: report::Header {
            track: track.to_owned(),
            goal: goal_file(ctx.root(), goal),
            plan,
            mode,
            branch,
            agent,
            generation,
            state: state.to_owned(),
            width: args.width,
            workers_live: 0,
            last_step: none(),
            next_action: none(),
            waiting_on: none(),
            decisions: none(),
            updated: report::now().to_string(),
        },
        body: String::new(),
    };
    let bytes = report.render().into_bytes();
    let name = file_name(track);
    let wrote = if previous.is_some() {
        run.replace(&[DIR, goal], &name, &bytes)
    } else {
        run.publish(&[DIR, goal], &name, &bytes)
    }
    .map_err(|error| write_failure(&error))?;
    let mut result = head("track open");
    result.insert("track".to_owned(), Value::from(track));
    result.insert("generation".to_owned(), Value::from(generation));
    result.insert(
        "path".to_owned(),
        Value::from(wrote.path.display().to_string()),
    );
    let mut lines = vec![
        format!("opened track {track} at generation {generation}, state {state}"),
        format!("path: {}", wrote.path.display()),
    ];
    with_degraded(&mut result, &mut lines, &wrote);
    Ok(Outcome::envelope(result, lines))
}

/// `hex track report`: updates the report of the current generation.
pub(super) fn report(ctx: &Ctx, args: &ReportArgs) -> Outcome {
    try_report(ctx, args).unwrap_or_else(|refusal| refusal.outcome("track report"))
}

fn unknown_track(goal: &str, track: &str) -> Refusal {
    Refusal::new(
        format!("no report for track {track} of goal {goal}"),
        "the meta opens a track first with `hex track open`",
    )
}

/// `next` with the fields `args` names replaced and `Updated` set.
fn apply(mut next: Report, args: &ReportArgs) -> Result<Report, Refusal> {
    let text =
        |flag: &str, value: Option<&String>| value.map(|value| clean(flag, value)).transpose();
    let last_step = text("--last-step", args.last_step.as_ref())?;
    let next_action = text("--next-action", args.next_action.as_ref())?;
    let waiting_on = text("--waiting-on", args.waiting_on.as_ref())?;
    let decisions = text("--decisions", args.decisions.as_ref())?;
    let body = args.body_file.as_deref().map(read_body).transpose()?;
    let header = &mut next.header;
    header.state.clone_from(&args.state);
    if let Some(live) = args.workers_live {
        header.workers_live = live;
    }
    for (slot, value) in [
        (&mut header.last_step, last_step),
        (&mut header.next_action, next_action),
        (&mut header.waiting_on, waiting_on),
        (&mut header.decisions, decisions),
    ] {
        if let Some(value) = value {
            *slot = value;
        }
    }
    if header.state == "blocked"
        && !["meta:", "human:"]
            .iter()
            .any(|prefix| header.next_action.starts_with(prefix))
    {
        return Err(Refusal::new(
            format!(
                "a blocked report of track {} has the Next action {:?}",
                header.track, header.next_action
            ),
            "pass --next-action starting with `meta:` or `human:` to say who must act",
        ));
    }
    header.updated = report::now().to_string();
    if let Some(body) = body {
        next.body = body;
    }
    Ok(next)
}

fn try_report(ctx: &Ctx, args: &ReportArgs) -> Result<Outcome, Refusal> {
    let goal = id("goal", &args.goal)?;
    let track = id("track", &args.track)?;
    if !STATES.contains(&args.state.as_str()) {
        return Err(Refusal::new(
            format!("{:?} is not a track state", args.state),
            format!("use one of {}", STATES.join(", ")),
        ));
    }
    let run = match RunDir::open(&common_dir(ctx)?, false) {
        Ok(run) => run,
        Err(RunDirError::Missing(_)) => return Err(unknown_track(goal, track)),
        Err(error) => return Err(run_failure(&error)),
    };
    let current = match load(&run, goal, track)? {
        Existing::Missing => return Err(unknown_track(goal, track)),
        Existing::Broken { why, .. } => {
            return Err(Refusal::new(
                format!("the report of track {track} is malformed: {why}"),
                "ask the meta to respawn the track with `hex track open`",
            ));
        }
        Existing::Valid(current) => *current,
    };
    let held = current.header.generation;
    if args.generation != held {
        return Err(Refusal::new(
            format!(
                "generation {} is not the current generation {held} of track {track}",
                args.generation
            ),
            "stop writing: a newer agent owns this track",
        ));
    }
    let from = current.header.state.as_str();
    if !report::next_states(from).contains(&args.state.as_str()) {
        let allowed = report::next_states(from);
        let fix = if allowed.is_empty() {
            format!("a {from} track takes no further report")
        } else {
            format!("from {from}, report one of {}", allowed.join(", "))
        };
        return Err(Refusal::new(
            format!("track {track} cannot go from {from} to {}", args.state),
            fix,
        ));
    }
    let next = apply(current, args)?;
    let wrote = run
        .replace(&[DIR, goal], &file_name(track), next.render().as_bytes())
        .map_err(|error| write_failure(&error))?;
    let mut result = head("track report");
    result.insert("track".to_owned(), Value::from(track));
    result.insert("generation".to_owned(), Value::from(held));
    result.insert("state".to_owned(), Value::from(args.state.as_str()));
    let mut lines = vec![format!(
        "track {track} reports {} at generation {held}",
        args.state
    )];
    with_degraded(&mut result, &mut lines, &wrote);
    Ok(Outcome::envelope(result, lines))
}

/// `hex track list`: every report of a goal with its derived `stale`.
pub(super) fn list(ctx: &Ctx, args: &ListArgs) -> Outcome {
    try_list(ctx, args).unwrap_or_else(|refusal| refusal.outcome("track list"))
}

fn try_list(ctx: &Ctx, args: &ListArgs) -> Result<Outcome, Refusal> {
    let goal = id("goal", &args.goal)?;
    let entries =
        report::read_entries(&common_dir(ctx)?, goal).map_err(|error| run_failure(&error))?;
    let now = report::now();
    let mut tracks = Vec::new();
    let mut lines = Vec::new();
    let mut broken = Vec::new();
    for entry in entries {
        match entry.parsed {
            Ok(parsed) => {
                let header = parsed.header;
                let stale = report::is_stale(&header, now);
                lines.push(format!(
                    "{}  {}{}  generation {}  workers {}  updated {}  next: {}",
                    header.track,
                    header.state,
                    if stale { " (stale)" } else { "" },
                    header.generation,
                    header.workers_live,
                    header.updated,
                    header.next_action,
                ));
                tracks.push(Value::Object(header.to_json(stale)));
            }
            Err(why) => {
                lines.push(format!("{}  malformed (stale): {why}", entry.track));
                let mut item = Map::new();
                item.insert("track".to_owned(), Value::from(entry.track.as_str()));
                item.insert("stale".to_owned(), Value::Bool(true));
                item.insert("malformed".to_owned(), Value::from(why.to_string()));
                tracks.push(Value::Object(item));
                broken.push(entry.track);
            }
        }
    }
    if broken.is_empty() {
        if lines.is_empty() {
            lines.push(format!("no tracks for goal {goal}"));
        }
        let mut result = head("track list");
        result.insert("goal".to_owned(), Value::from(goal));
        result.insert("tracks".to_owned(), Value::Array(tracks));
        return Ok(Outcome::envelope(result, lines));
    }
    let refusal = Refusal::new(
        format!(
            "{} of the reports of goal {goal} are malformed: {}",
            broken.len(),
            broken.join(", ")
        ),
        "ask the meta to respawn each of them with `hex track open`",
    );
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(false));
    result.insert("command".to_owned(), Value::from("track list"));
    result.insert("error".to_owned(), Value::from(refusal.error.as_str()));
    result.insert("fix".to_owned(), Value::from(refusal.fix.as_str()));
    result.insert("goal".to_owned(), Value::from(goal));
    result.insert("tracks".to_owned(), Value::Array(tracks));
    lines.extend(refusal.lines());
    Ok(Outcome::envelope_with(result, lines, 1))
}
