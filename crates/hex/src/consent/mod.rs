//! `hex consent`: what an agent checks about a human's signed answer. Both
//! verbs only read files; neither signs, opens a socket or writes.

mod log;
mod reason;
mod verify;

use clap::{Args as ClapArgs, Subcommand};

use crate::cli::Ctx;
use crate::envelope::Outcome;

/// Arguments of `hex consent`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The consent verb.
    #[command(subcommand)]
    pub cmd: Cmd,
}

/// The verbs of `hex consent`.
#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Verify the signed consent that answered a decision.
    Verify(VerifyArgs),
    /// List the consent entries of the gate's audit log.
    Log(LogArgs),
}

/// Arguments of `hex consent verify`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct VerifyArgs {
    /// The consent record id.
    pub record_id: String,
    /// The decision the consent must answer.
    #[arg(long, value_name = "ID")]
    pub decision: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// Arguments of `hex consent log`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct LogArgs {
    /// Only entries on or after this date.
    #[arg(long, value_name = "DATE")]
    pub since: Option<String>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

impl Args {
    /// True when the verb was given `--json`.
    #[must_use]
    pub fn json(&self) -> bool {
        match &self.cmd {
            Cmd::Verify(a) => a.json,
            Cmd::Log(a) => a.json,
        }
    }
}

/// Runs the consent verb `args` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Verify(a) => verify::run(ctx, a),
        Cmd::Log(a) => log::run(ctx, a),
    }
}
