//! `hex retro`: the friction inbox and ledger.

mod callkey;
mod entry;
mod fold;
mod inputs;
mod ledger;
mod mine;
mod num;
mod paths;
mod route;
mod scan;
mod seed;
mod store;
mod thresholds;
mod verbs;

use std::path::Path;

use clap::{Args as ClapArgs, Subcommand};

use crate::cli::Ctx;
use crate::envelope::Outcome;

/// A refusal: the exit code and the text after `Error: `.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Die {
    code: u8,
    msg: String,
}

impl Die {
    /// Exit 2: the input is invalid and nothing was written.
    fn invalid(msg: String) -> Self {
        Self { code: 2, msg }
    }

    /// Exit 3: the environment cannot serve the verb.
    fn env(msg: String) -> Self {
        Self { code: 3, msg }
    }
}

/// Arguments of `hex retro`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Print the resolved inbox, ledger and reports paths.
    Where,
    /// Validate and list the inbox entries.
    Read,
    /// Write one friction entry to the inbox.
    #[command(infer_long_args = true)]
    Capture {
        /// What kind of friction.
        #[arg(long, value_parser = ["slow", "inconvenient", "pitfall", "defect"])]
        kind: String,
        /// Whether a different codebase would hit it too.
        #[arg(long, value_parser = ["harness", "project"])]
        scope: String,
        /// The skill, rule or agent, or `project`.
        #[arg(long)]
        artifact: String,
        /// The friction.
        #[arg(long)]
        what: String,
        /// The observable symptom.
        #[arg(long)]
        tell: String,
        /// How much it hurt.
        #[arg(long, value_parser = ["low", "medium", "high"])]
        severity: Option<String>,
        /// The edit that would remove it.
        #[arg(long)]
        proposed_change: Option<String>,
        /// A pointer to the evidence.
        #[arg(long)]
        evidence: Option<String>,
    },
    /// Mine transcripts for slow and pitfall entries.
    #[command(infer_long_args = true)]
    Mine {
        /// A transcripts directory instead of the default.
        #[arg(long)]
        transcripts: Option<String>,
    },
    /// Apply a decisions file to the ledger.
    #[command(infer_long_args = true, allow_negative_numbers = true)]
    Fold {
        /// The decisions file.
        decisions: String,
        /// Wall-clock minutes the retro took.
        #[arg(long)]
        wall_min: Option<f64>,
    },
    /// Import seed entries from an entries file, or the harness entries of a sibling checkout.
    #[command(infer_long_args = true)]
    Import {
        /// The entries file.
        #[arg(required_unless_present = "from")]
        entries: Option<String>,
        /// A checkout whose harness entries are copied into this inbox; it is only read.
        #[arg(long, value_name = "CHECKOUT", conflicts_with = "entries")]
        from: Option<String>,
    },
    /// Route retro proposals mechanically; reads only.
    Route {
        /// The proposals file.
        proposals: String,
    },
}

/// Runs `hex retro`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match serve(&args.cmd, &ctx.start_dir()) {
        Ok(stdout) => Outcome::Raw { stdout, code: 0 },
        Err(die) => Outcome::Refused {
            stderr: format!("Error: {}", die.msg),
            code: die.code,
        },
    }
}

/// The thresholds are read first, before anything touches the repository.
fn serve(cmd: &Cmd, cwd: &Path) -> Result<String, Die> {
    let th = thresholds::load().ok_or_else(|| Die::env("thresholds table not found".to_owned()))?;
    match cmd {
        Cmd::Where => verbs::where_(cwd),
        Cmd::Read => verbs::read(cwd),
        Cmd::Capture {
            kind,
            scope,
            artifact,
            what,
            tell,
            severity,
            proposed_change,
            evidence,
        } => verbs::capture(
            cwd,
            &verbs::Capture {
                kind,
                scope,
                artifact,
                what,
                tell,
                severity: severity.as_deref(),
                proposed_change: proposed_change.as_deref(),
                evidence: evidence.as_deref(),
            },
        ),
        Cmd::Mine { transcripts } => mine::mine(cwd, transcripts.as_deref(), &th),
        Cmd::Fold {
            decisions,
            wall_min,
        } => fold::fold(cwd, decisions, *wall_min, &th),
        Cmd::Import { entries, from } => match from {
            Some(checkout) => seed::import_from(cwd, checkout),
            None => seed::import(cwd, entries.as_deref().unwrap_or_default()),
        },
        Cmd::Route { proposals } => route::route(proposals),
    }
}
