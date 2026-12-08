//! `hex queue proceed`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::git;
use crate::py::py_strip;
use crate::queue::fold;
use crate::queue::store::{self, Stored};
use crate::queue::types::{Class, Event, EventKind, SCHEMA_VERSION, State};
use crate::report::Refusal;

/// Arguments of `hex queue proceed`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters.
    pub id: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

fn head(ctx: &Ctx) -> Result<String, Refusal> {
    let out = git::run(ctx.root(), &["rev-parse", "HEAD"]);
    let sha = py_strip(&out.stdout);
    if out.success() && !sha.is_empty() {
        Ok(sha.to_owned())
    } else {
        Err(Refusal::new(
            "cannot read HEAD for the base of the event",
            "commit once in this repository",
        ))
    }
}

fn move_record(ctx: &Ctx, command: &str, given: &str, kind: EventKind) -> Result<Outcome, Refusal> {
    let (common_dir, queue) = store::load(ctx.root())?;
    let now = fold::now();
    let (stored, view) = queue.resolve(given, &now)?;
    let id = view.question.id.clone();
    if view.state.is_terminal() {
        return Err(Refusal::new(
            format!(
                "decision {id} is {}, and no run verb moves it",
                view.state.as_str()
            ),
            "raise a new decision instead",
        ));
    }
    let proceeding = kind == EventKind::Proceeded;
    if proceeding && view.question.class == Class::OneWay {
        return Err(Refusal::new(
            format!("decision {id} is one_way, and only a human's answer releases it"),
            "answer it with `hex queue answer`",
        ));
    }
    let goal = if proceeding {
        State::Assumed
    } else {
        State::Parked
    };
    let noop = fold::run_state(&stored.events, view.question.class) == goal;
    let mut state = view.state;
    let mut degraded = None;
    if !noop {
        let base_sha = head(ctx)?;
        let data = if proceeding {
            json!({"option": view.question.recommended, "base_sha": base_sha})
        } else {
            json!({"base_sha": base_sha})
        };
        let event = Event {
            schema_version: SCHEMA_VERSION,
            decision: id.clone(),
            kind,
            at: now.clone(),
            by: "meta".to_owned(),
            data,
        };
        degraded = store::append_event(&common_dir, &event)?.degraded;
        let mut after: Stored = stored.clone();
        after.events.push(event);
        state = fold::fold(&after, &now)?.state;
    }
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from(command));
    result.insert("id".to_owned(), Value::from(id.as_str()));
    result.insert("state".to_owned(), Value::from(state.as_str()));
    result.insert("noop".to_owned(), Value::Bool(noop));
    if let Some(degraded) = degraded {
        result.insert("degraded".to_owned(), Value::from(degraded));
    }
    let held = if noop { " (no change)" } else { "" };
    let line = format!("{id} {}{held}", state.as_str());
    Ok(Outcome::envelope(result, vec![line]))
}

/// Writes the run event `kind` on the decision `given` names, unless the run
/// already holds that position. Shared by `proceed` and `park`.
pub(super) fn transition(ctx: &Ctx, command: &str, given: &str, kind: EventKind) -> Outcome {
    move_record(ctx, command, given, kind).unwrap_or_else(|refusal| refusal.outcome(command))
}

/// Proceeds on the recommendation of the decision `args.id` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    transition(ctx, "queue proceed", &args.id, EventKind::Proceeded)
}
