//! `hex queue list`.

use std::collections::BTreeSet;

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

use super::show::{flat, quoted};
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::fold;
use crate::queue::session;
use crate::queue::store;
use crate::queue::types::{Folded, State};
use crate::report::Refusal;

/// Every state, in the order the fold lists them.
const STATES: [State; 7] = [
    State::Superseded,
    State::Withdrawn,
    State::Applied,
    State::Frozen,
    State::Answered,
    State::Parked,
    State::Assumed,
];

/// Arguments of `hex queue list`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// Only decisions in this state.
    #[arg(
        long,
        value_name = "STATE",
        value_parser = ["superseded", "withdrawn", "applied", "frozen", "answered", "parked", "assumed"]
    )]
    pub state: Option<String>,
    /// Only answered or frozen decisions that wait for the meta to apply them.
    #[arg(long)]
    pub due: bool,
    /// Only decisions of this goal file.
    #[arg(long, value_name = "GOAL")]
    pub goal: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

fn wanted(view: &Folded, args: &Args) -> bool {
    args.state
        .as_deref()
        .is_none_or(|state| view.state.as_str() == state)
        && (!args.due || matches!(view.state, State::Answered | State::Frozen))
        && args
            .goal
            .as_deref()
            .is_none_or(|goal| view.question.goal == goal)
}

fn row(view: &Folded) -> Value {
    json!({
        "id": view.question.id,
        "state": view.state.as_str(),
        "class": view.question.class.as_str(),
        "overdue": view.overdue,
        "raised_by": flat(&view.question.raised_by),
        "question": flat(&view.question.question),
    })
}

/// One line: what the spine computed first, the agent's words last.
fn line(view: &Folded) -> String {
    let overdue = if view.overdue { " overdue" } else { "" };
    let reversal = if view.state == State::Frozen {
        " (reversal in progress)"
    } else {
        ""
    };
    format!(
        "{} {}{overdue}{reversal} {} {} {}",
        view.question.id,
        view.state.as_str(),
        view.question.class.as_str(),
        flat(&view.question.raised_by),
        quoted(&view.question.question)
    )
}

fn list(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let (common_dir, queue) = store::load(ctx.root())?;
    let views = fold::fold_all(&queue.records, &fold::now())?;
    // A named goal is listed from any worktree (`adr_0036` C-3607).
    let hidden = if args.goal.is_none() && !views.is_empty() {
        session::hidden_goals(ctx.root(), &common_dir).map_err(|error| {
            Refusal::new(error.to_string(), "repair or remove the goal session file")
        })?
    } else {
        BTreeSet::new()
    };
    let (others, picked): (Vec<&Folded>, Vec<&Folded>) = views
        .iter()
        .filter(|view| wanted(view, args))
        .partition(|view| hidden.contains(&view.question.goal));
    let mut counts = Map::new();
    for state in STATES {
        let count = picked.iter().filter(|view| view.state == state).count();
        counts.insert(state.as_str().to_owned(), Value::from(count));
    }
    let mut lines: Vec<String> = picked.iter().map(|view| line(view)).collect();
    if lines.is_empty() {
        lines.push("no decisions".to_owned());
    }
    lines.extend(queue.notes.iter().map(|note| format!("note: {note}")));
    if !others.is_empty() {
        let (noun, verb) = if others.len() == 1 {
            ("decision", "is")
        } else {
            ("decisions", "are")
        };
        lines.push(format!(
            "note: {} {noun} of other live goal loops {verb} not shown; name one with --goal",
            others.len()
        ));
    }

    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("queue list"));
    result.insert(
        "records".to_owned(),
        Value::Array(picked.iter().map(|view| row(view)).collect()),
    );
    result.insert("counts".to_owned(), Value::Object(counts));
    if !others.is_empty() {
        result.insert("other_goals".to_owned(), Value::from(others.len()));
    }
    if !queue.notes.is_empty() {
        result.insert("notes".to_owned(), json!(queue.notes));
    }
    Ok(Outcome::envelope(result, lines))
}

/// Lists the decisions `args` selects.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    list(ctx, args).unwrap_or_else(|refusal| refusal.outcome("queue list"))
}
