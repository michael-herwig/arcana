//! `hex config`: resolve and check the Preferences block.

use clap::{Args as ClapArgs, Subcommand};

mod block;
mod check;
mod ctx;
mod difflib;
pub(crate) mod doors;
mod int;
mod json;
pub(crate) mod md;
pub(crate) mod resolved;
mod rules;
mod sections;
mod tiers;
mod tree;
mod vocab;
mod workflow;
mod yaml;

pub(crate) use resolved::resolve;

use crate::brief;
use crate::cli::Ctx;
use crate::envelope::Outcome;

/// Arguments of `hex config`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Resolve every setting with its source.
    #[command(infer_long_args = true)]
    Resolve {
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// Render the announce block.
        #[arg(long)]
        announce: bool,
        /// With --announce: add the plan, width, branches and runtime lines.
        #[arg(long, value_name = "PLAN")]
        plan: Option<String>,
    },
    /// Check the Preferences block.
    #[command(infer_long_args = true)]
    Check {
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Resolve { json, .. } | Cmd::Check { json } => json,
        }
    }
}

/// Runs `hex config`; `resolve --announce` is the brief family's.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Resolve {
            json,
            announce: true,
            plan,
        } => brief::announce_cli(ctx, plan.as_deref(), *json),
        Cmd::Resolve { .. } => {
            let resolved = resolve(ctx.root());
            Outcome::envelope(resolved.to_json(), resolved.lines())
        }
        Cmd::Check { .. } => {
            let found = check::check(ctx.root());
            let code = u8::from(!found.ok());
            Outcome::envelope_with(found.to_json(), found.lines(), code)
        }
    }
}
