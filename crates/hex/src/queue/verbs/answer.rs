//! `hex queue answer`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::answer::{self, AnswerError, AnswerInput, Answered};
use crate::queue::store::StoreError;
use crate::queue::types::{Credential, Origin, Surface};
use crate::report::Refusal;
use crate::rundir;

const COMMAND: &str = "queue answer";

/// Arguments of `hex queue answer`. The answer is always the human's typed
/// words; there is no credential flag.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters.
    pub id: String,
    /// The option key the human chose, `a` to `f`.
    #[arg(long, value_name = "KEY")]
    pub option: String,
    /// The human's own message, at most 500 characters.
    #[arg(long, value_name = "TEXT")]
    pub quote: String,
    /// A note to keep with the answer, at most 2,000 characters.
    #[arg(long, value_name = "TEXT")]
    pub note: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

fn record(ctx: &Ctx, args: &Args) -> Result<Outcome, AnswerError> {
    let common_dir = rundir::common_dir(ctx.root())
        .map_err(|error| AnswerError::Store(StoreError::Run(error)))?;
    let input = AnswerInput {
        option: args.option.clone(),
        note: args.note.clone(),
        credential: Credential::Typed,
        quote: Some(args.quote.clone()),
        signature: None,
        origin: Origin {
            surface: Surface::Cli,
            server_id: None,
            epoch: None,
        },
    };
    Ok(report(&answer::answer(&common_dir, &args.id, &input)?))
}

fn report(done: &Answered) -> Outcome {
    let flag = |value: Option<bool>| value.map_or(Value::Null, Value::Bool);
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from(COMMAND));
    result.insert("id".to_owned(), Value::from(done.id.as_str()));
    result.insert("state".to_owned(), Value::from(done.state.as_str()));
    result.insert(
        "credential".to_owned(),
        Value::from(done.credential.as_str()),
    );
    result.insert("corroborated".to_owned(), flag(done.corroborated));
    if done.witnessed.is_some() {
        result.insert("witnessed".to_owned(), flag(done.witnessed));
    }
    result.insert("noop".to_owned(), Value::Bool(done.noop));
    let held = if done.noop { " (no change)" } else { "" };
    let line = format!("{} {}{held}", done.id, done.state.as_str());
    let mut lines = vec![line];
    if done.credential == Credential::Typed && done.witnessed == Some(false) {
        lines.push("note: accepted without a witnessed turn".to_owned());
    }
    Outcome::envelope(result, lines)
}

fn refusal(error: AnswerError) -> Outcome {
    let not_witnessed = matches!(error, AnswerError::NotWitnessed(_));
    let mut outcome = Refusal::from(error).outcome(COMMAND);
    if not_witnessed && let Outcome::Envelope { result, .. } = &mut outcome {
        result.insert("reason".to_owned(), Value::from("not_witnessed"));
    }
    outcome
}

/// Records the answer `args` carries.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    record(ctx, args).unwrap_or_else(refusal)
}
