//! `hex queue withdraw`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::types::{Event, EventKind, SCHEMA_VERSION, State};
use crate::queue::{fold, ledger, store};
use crate::report::Refusal;

const COMMAND: &str = "queue withdraw";

/// Arguments of `hex queue withdraw`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters.
    pub id: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

fn report(id: &str, state: State, noop: bool) -> Outcome {
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from(COMMAND));
    result.insert("id".to_owned(), Value::from(id));
    result.insert("state".to_owned(), Value::from(state.as_str()));
    result.insert("noop".to_owned(), Value::Bool(noop));
    let held = if noop { " (no change)" } else { "" };
    Outcome::envelope(result, vec![format!("{id} {}{held}", state.as_str())])
}

fn withdraw(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let (common_dir, queue) = store::load(ctx.root())?;
    let now = fold::now();
    let (_, view) = queue.resolve(&args.id, &now)?;
    let id = view.question.id.as_str();
    match view.state {
        State::Withdrawn => return Ok(report(id, State::Withdrawn, true)),
        State::Answered | State::Frozen => {
            return Err(Refusal::new(
                format!(
                    "decision {id} is {}, and withdraw is refused",
                    view.state.as_str()
                ),
                format!("settle the answer with `hex queue apply {id}`"),
            ));
        }
        State::Applied | State::Superseded => {
            return Err(Refusal::new(
                format!(
                    "decision {id} is {}, and withdraw is refused",
                    view.state.as_str()
                ),
                "raise a new decision instead",
            ));
        }
        State::Parked | State::Assumed => {}
    }
    let rows = ledger::rows(ctx.root(), &common_dir, id)?;
    if !rows.is_empty() {
        let shas: Vec<&str> = rows
            .iter()
            .map(|row| row.sha.get(..7).unwrap_or(&row.sha))
            .collect();
        return Err(Refusal::new(
            format!(
                "decision {id} has commits resting on it, so withdraw is refused: {}",
                shas.join(", ")
            ),
            format!("answer it with `hex queue answer {id}` and apply the answer instead"),
        ));
    }
    let event = Event {
        schema_version: SCHEMA_VERSION,
        decision: id.to_owned(),
        kind: EventKind::Withdrawn,
        at: now,
        by: "meta".to_owned(),
        data: json!({}),
    };
    store::append_event(&common_dir, &event)?;
    Ok(report(id, State::Withdrawn, false))
}

/// Withdraws the decision `args.id` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    withdraw(ctx, args).unwrap_or_else(|refusal| refusal.outcome(COMMAND))
}
