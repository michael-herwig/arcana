//! `hex goal`: the goal loop; render the paste, start, check, pause, resume, status.

mod check;
mod file;
mod permissions;
mod queue_status;
mod render;
mod session;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
pub(crate) use file::deadline_at;

use crate::cli::Ctx;
use crate::envelope::Outcome;

/// How the paste is carried.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Carrier {
    Guard,
    Goal,
    Auto,
}

/// Arguments of `hex goal`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Print the paste that starts the loop, and record the permissions it approves.
    #[command(infer_long_args = true, allow_negative_numbers = true)]
    Render {
        /// The goal file.
        goal: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// What carries the paste.
        #[arg(long, value_enum, default_value = "auto")]
        carrier: Carrier,
        /// Longest paste, in characters.
        #[arg(long, default_value_t = 4000)]
        limit: i64,
        /// The feature branch.
        #[arg(long)]
        branch: Option<String>,
        /// A pull request that already exists.
        #[arg(long)]
        existing_pr: Option<String>,
    },
    /// Start the loop and write its session file.
    #[command(infer_long_args = true)]
    Start {
        /// The goal file.
        goal: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The session id; the environment's when omitted.
        #[arg(long)]
        session: Option<String>,
        /// Take over a session another one started.
        #[arg(long)]
        rebind: bool,
        /// Take the permissions printed last instead of the running loop's.
        #[arg(long)]
        renew: bool,
    },
    /// Say whether the goal is done.
    #[command(infer_long_args = true)]
    Check {
        /// The goal file.
        goal: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Pause the loop until a wake time.
    #[command(infer_long_args = true)]
    Pause {
        /// The goal file.
        goal: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// When to wake.
        #[arg(long)]
        wake: String,
    },
    /// Resume a paused loop.
    #[command(infer_long_args = true)]
    Resume {
        /// The goal file.
        goal: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Show the loop's session.
    #[command(infer_long_args = true)]
    Status {
        /// The goal file; the open goals when omitted.
        goal: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Render { json, .. }
            | Cmd::Start { json, .. }
            | Cmd::Check { json, .. }
            | Cmd::Pause { json, .. }
            | Cmd::Resume { json, .. }
            | Cmd::Status { json, .. } => json,
        }
    }
}

/// Runs `hex goal`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Render {
            goal,
            carrier,
            limit,
            branch,
            existing_pr,
            ..
        } => render::run(
            ctx,
            &render::Options {
                goal,
                carrier: *carrier,
                limit: *limit,
                branch: branch.as_deref(),
                existing_pr: existing_pr.as_deref(),
            },
        ),
        Cmd::Start {
            goal,
            session,
            rebind,
            renew,
            ..
        } => session::start(
            ctx,
            &session::StartOptions {
                goal,
                session: session.as_deref(),
                rebind: *rebind,
                renew: *renew,
            },
        ),
        Cmd::Check { goal, .. } => check::run(ctx, goal),
        Cmd::Pause { goal, wake, .. } => session::pause(ctx, goal, wake),
        Cmd::Resume { goal, .. } => session::resume(ctx, goal),
        Cmd::Status { goal, .. } => session::status(ctx, goal.as_deref()),
    }
}
