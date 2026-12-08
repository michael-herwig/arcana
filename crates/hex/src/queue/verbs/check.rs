//! `hex queue check`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value, json};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::check::{self, RangeCheck};
use crate::report::Refusal;

const COMMAND: &str = "queue check";

/// Arguments of `hex queue check`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The commit range `a..b` about to be merged.
    #[arg(long, value_name = "RANGE")]
    pub range: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

fn lines(range: &str, found: &RangeCheck) -> Vec<String> {
    if !found.blocked {
        return vec![format!("{range} may merge")];
    }
    let mut lines = vec![format!("{range} is blocked")];
    for blocking in &found.blocking {
        let shas: Vec<&str> = blocking.shas.iter().map(|sha| short(sha)).collect();
        lines.push(format!(
            "  {}: {} ({})",
            blocking.id,
            blocking.reason,
            shas.join(", ")
        ));
        lines.push(format!(
            "  Fix: `hex queue show {id}`, then `hex queue answer {id}`",
            id = blocking.id
        ));
    }
    if let Some(id) = &found.raised {
        lines.push(format!(
            "raised {id}: answer it with `hex queue answer {id}`"
        ));
    }
    lines
}

fn outcome(range: &str, found: &RangeCheck) -> Outcome {
    let blocking: Vec<Value> = found
        .blocking
        .iter()
        .map(|entry| json!({"id": entry.id, "reason": entry.reason, "shas": entry.shas}))
        .collect();
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(!found.blocked));
    result.insert("command".to_owned(), Value::from(COMMAND));
    result.insert("blocked".to_owned(), Value::Bool(found.blocked));
    result.insert("blocking".to_owned(), Value::Array(blocking));
    if let Some(id) = &found.raised {
        result.insert("raised".to_owned(), Value::from(id.as_str()));
    }
    Outcome::envelope(result, lines(range, found))
}

fn verdict(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let found = check::check_range(ctx.root(), &args.range)?;
    Ok(outcome(&args.range, &found))
}

/// Checks the merge range `args.range` names. Exits 1 when it is blocked.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    verdict(ctx, args).unwrap_or_else(|refusal| refusal.outcome(COMMAND))
}
