//! `hex queue park`.

use clap::Args as ClapArgs;

use super::proceed::transition;
use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::queue::types::EventKind;

/// Arguments of `hex queue park`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct Args {
    /// The decision id, or its unique last 6 characters.
    pub id: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// Parks the decision `args.id` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    transition(ctx, "queue park", &args.id, EventKind::Parked)
}
