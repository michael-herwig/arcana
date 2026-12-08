//! `hex track`: the report file each track of a goal loop keeps for the meta,
//! under `<git common dir>/hex/tracks/<goal slug>/<track id>.md`.

pub mod report;
mod verbs;

use std::path::PathBuf;

use clap::{Args as ClapArgs, Subcommand};

use crate::cli::Ctx;
use crate::envelope::Outcome;

pub use report::{parse_header, read_all};

/// Arguments of `hex track`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The track verb.
    #[command(subcommand)]
    pub cmd: Cmd,
}

/// The verbs of `hex track`.
#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Create a track's report file when its agent is spawned.
    Open(OpenArgs),
    /// Update a track's report file.
    Report(ReportArgs),
    /// List the report files of a goal.
    List(ListArgs),
}

/// Arguments of `hex track open`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct OpenArgs {
    /// The goal slug.
    pub goal: String,
    /// The track id.
    pub track: String,
    /// The mode the track runs, such as `/hex-execute`.
    #[arg(long, value_name = "MODE")]
    pub mode: String,
    /// The plan file the track follows.
    #[arg(long, value_name = "PATH")]
    pub plan: String,
    /// The track's branch.
    #[arg(long, value_name = "BRANCH")]
    pub branch: String,
    /// The agent id of this generation.
    #[arg(long, value_name = "ID")]
    pub agent: String,
    /// The worker width.
    #[arg(long, value_name = "N")]
    pub width: u32,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// Arguments of `hex track report`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct ReportArgs {
    /// The goal slug.
    pub goal: String,
    /// The track id.
    pub track: String,
    /// The generation the caller was spawned as; a report from another one is refused.
    #[arg(long, value_name = "N")]
    pub generation: u32,
    /// The track's new state.
    #[arg(long, value_name = "STATE")]
    pub state: String,
    /// Workers the track reports live.
    #[arg(long, value_name = "N")]
    pub workers_live: Option<u32>,
    /// The last step and its outcome.
    #[arg(long, value_name = "TEXT")]
    pub last_step: Option<String>,
    /// What the track does next.
    #[arg(long, value_name = "TEXT")]
    pub next_action: Option<String>,
    /// Workers the track waits on.
    #[arg(long, value_name = "TEXT")]
    pub waiting_on: Option<String>,
    /// Decisions the track rests on, with their states.
    #[arg(long, value_name = "TEXT")]
    pub decisions: Option<String>,
    /// A file, outside `.git`, holding the report body of at most 60 lines.
    #[arg(long, value_name = "PATH")]
    pub body_file: Option<PathBuf>,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

/// Arguments of `hex track list`.
#[derive(Debug, ClapArgs)]
#[command(infer_long_args = true)]
pub struct ListArgs {
    /// The goal slug.
    pub goal: String,
    /// Print one JSON object instead of text lines.
    #[arg(long)]
    pub json: bool,
}

impl Args {
    /// True when the verb was given `--json`.
    #[must_use]
    pub fn json(&self) -> bool {
        match &self.cmd {
            Cmd::Open(a) => a.json,
            Cmd::Report(a) => a.json,
            Cmd::List(a) => a.json,
        }
    }
}

/// Runs the track verb `args` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Open(a) => verbs::open(ctx, a),
        Cmd::Report(a) => verbs::report(ctx, a),
        Cmd::List(a) => verbs::list(ctx, a),
    }
}
