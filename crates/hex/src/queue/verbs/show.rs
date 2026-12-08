//! `hex queue show`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::fold;
use crate::queue::ledger;
use crate::queue::store;
use crate::queue::types::{Folded, QuestionOption};
use crate::report::Refusal;

/// The longest echo of agent-written text, in characters.
const ECHO_MAX: usize = 120;

/// Arguments of `hex queue show`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters.
    pub id: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// `text` on one line, control characters blanked, `"` turned into `'` and
/// cut to 120 characters with `…`: the form agent-written text takes in a
/// message, so it cannot close its own quote or break its own line.
pub(crate) fn flat(text: &str) -> String {
    let one: String = text
        .chars()
        .map(|c| match c {
            '"' => '\'',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let one = one.trim();
    if one.chars().count() > ECHO_MAX {
        let head: String = one.chars().take(ECHO_MAX - 1).collect();
        format!("{head}…")
    } else {
        one.to_owned()
    }
}

/// [`flat`] inside double quotes.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", flat(text))
}

fn option_line(option: &QuestionOption, recommended: &str) -> String {
    let star = if option.key == recommended {
        " (recommended)"
    } else {
        ""
    };
    let value = option
        .value
        .as_deref()
        .map_or_else(String::new, |value| format!(" = {}", flat(value)));
    format!(
        "  {}{star}: {} -> {}{value}",
        option.key,
        quoted(&option.label),
        quoted(&option.consequence)
    )
}

/// The text lines: what the spine computed first, then the agent's words
/// under a label that says so.
fn lines(view: &Folded) -> Vec<String> {
    let question = &view.question;
    let overdue = if view.overdue { " (overdue)" } else { "" };
    let mut out = vec![
        format!("{}: {}{overdue}", question.id, view.state.as_str()),
        format!(
            "class: {} (reasons: {})",
            question.class.as_str(),
            question.class_reasons.join(", ")
        ),
        format!(
            "raised by {} for {}, created {}, expires {}",
            flat(&question.raised_by),
            flat(&question.goal),
            question.created,
            question.expires_at
        ),
    ];
    if let Some(source) = &question.source {
        let rev = question
            .source_rev
            .as_deref()
            .unwrap_or("an uncommitted revision");
        out.push(format!("source: {} at {rev}", flat(source)));
    }
    let blocks = &question.blocks;
    for (label, items) in [
        ("blocks steps", &blocks.steps),
        ("blocks tracks", &blocks.tracks),
        ("blocks paths", &blocks.paths),
        ("blocks symbols", &blocks.symbols),
        ("acts", &question.acts),
    ] {
        if !items.is_empty() {
            let shown: Vec<String> = items.iter().map(|item| flat(item)).collect();
            out.push(format!("{label}: {}", shown.join(", ")));
        }
    }
    if let Some(answer) = &view.answer {
        out.push(format!(
            "answer: option {} at {}",
            answer.option, answer.answered_at
        ));
    }
    out.push(format!(
        "events: {}, proposals: {}, ledger: {}",
        view.events.len(),
        view.proposals.len(),
        view.ledger.len()
    ));
    for event in &view.events {
        out.push(format!(
            "  {} {} by {}",
            event.at,
            event.kind.as_str(),
            flat(&event.by)
        ));
    }
    out.extend(view.notes.iter().map(|note| format!("note: {note}")));
    out.push("agent-written, quoted and cut to 120 characters:".to_owned());
    out.push(format!("question: {}", quoted(&question.question)));
    out.push(format!("rationale: {}", quoted(&question.rationale)));
    out.extend(
        question
            .options
            .iter()
            .map(|option| option_line(option, &question.recommended)),
    );
    out
}

fn show(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let (_, queue) = store::load(ctx.root())?;
    let (_, mut view) = queue.resolve(&args.id, &fold::now())?;
    // Unlike the gates, show prints what it can: a ledger git cannot derive becomes a note.
    match ledger::rows_of(ctx.root(), &[&view]) {
        Ok(rows) => view.ledger = rows.into_iter().next().unwrap_or_default(),
        Err(error) => view.notes.push(format!("ledger unavailable: {error}")),
    }
    let record = serde_json::to_value(&view).map_err(|error| {
        Refusal::new(
            format!("cannot serialise the record: {error}"),
            "report this as a defect in hex",
        )
    })?;
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("queue show"));
    result.insert("record".to_owned(), record);
    Ok(Outcome::envelope(result, lines(&view)))
}

/// Shows the decision `args.id` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    show(ctx, args).unwrap_or_else(|refusal| refusal.outcome("queue show"))
}
