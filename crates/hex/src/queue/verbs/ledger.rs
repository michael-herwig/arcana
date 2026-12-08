//! `hex queue ledger`.

use clap::Args as ClapArgs;
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::{fold, ledger, store, types::LedgerRow};
use crate::report::Refusal;

/// Arguments of `hex queue ledger`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters; every decision when absent.
    pub id: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

fn line(id: &str, row: &LedgerRow) -> String {
    format!(
        "{id} {} {} {} {}{}",
        row.sha.get(..7).unwrap_or(&row.sha),
        row.via.as_str(),
        row.branch,
        if row.pushed { "pushed" } else { "local" },
        if row.merged { " merged" } else { "" }
    )
}

fn ledger(ctx: &Ctx, args: &Args) -> Result<Outcome, Refusal> {
    let (_, queue) = store::load(ctx.root())?;
    let now = fold::now();
    // One fold and one repository read serve every record asked about.
    let views = match &args.id {
        Some(given) => vec![queue.resolve(given, &now)?.1],
        None => fold::fold_all(&queue.records, &now)?,
    };
    let by_record = ledger::rows_of(ctx.root(), &views.iter().collect::<Vec<_>>())?;
    let mut rows = Vec::new();
    let mut lines = Vec::new();
    for (view, found) in views.iter().zip(by_record) {
        let id = view.question.id.as_str();
        for row in found {
            lines.push(line(id, &row));
            let mut value = serde_json::to_value(&row).map_err(|error| {
                Refusal::new(
                    format!("cannot serialise a ledger row: {error}"),
                    "report this as a defect in hex",
                )
            })?;
            if let (None, Some(object)) = (&args.id, value.as_object_mut()) {
                object.insert("id".to_owned(), Value::from(id));
            }
            rows.push(value);
        }
    }
    if lines.is_empty() {
        lines.push("no commits rest on the decisions".to_owned());
    }
    let mut result = Map::new();
    result.insert("ok".to_owned(), Value::Bool(true));
    result.insert("command".to_owned(), Value::from("queue ledger"));
    result.insert("rows".to_owned(), Value::Array(rows));
    Ok(Outcome::envelope(result, lines))
}

/// Lists the commits resting on the decision `args.id` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    ledger(ctx, args).unwrap_or_else(|refusal| refusal.outcome("queue ledger"))
}
