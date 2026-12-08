//! `hex goal`: the goal loop; render the paste, needs, start, check, pause, resume, status.

mod check;
mod file;
mod items;
mod needs;
mod queue_status;
mod render;
mod session;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
pub(crate) use file::deadline_at;

use crate::cli::Ctx;
use crate::envelope::Outcome;

/// The flags `render` and `needs` share: what the paste grants and withholds.
struct Flags<'a> {
    grants: &'a [String],
    local_grants: &'a [String],
    withhold: &'a [String],
    issues: bool,
    unprotect: &'a [String],
}

/// How the paste is carried.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Carrier {
    Guard,
    Goal,
    Auto,
}

/// The finalize actions a grant can withhold.
const ACTS: [&str; 4] = ["force-push", "pr", "ready", "dispatch"];

/// Arguments of `hex goal`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Print the paste that starts the loop.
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
        /// A grant the loop may use.
        #[arg(long)]
        grant: Vec<String>,
        /// A grant that stays local.
        #[arg(long)]
        local_grant: Vec<String>,
        /// A finalize action the loop may not take.
        #[arg(long, value_parser = ACTS)]
        withhold: Vec<String>,
        /// The loop may open issues.
        #[arg(long)]
        issues: bool,
        /// A pull request that already exists.
        #[arg(long)]
        existing_pr: Option<String>,
        /// A protection the loop may lift.
        #[arg(long)]
        unprotect: Vec<String>,
        /// A condition that stops the loop.
        #[arg(long)]
        stop: Vec<String>,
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
        /// A protection the loop may lift.
        #[arg(long)]
        unprotect: Vec<String>,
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
    /// The grants a loop needs, and recording them.
    #[command(infer_long_args = true)]
    Needs {
        /// The goal file.
        goal: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// A grant the loop may use.
        #[arg(long)]
        grant: Vec<String>,
        /// A grant that stays local.
        #[arg(long)]
        local_grant: Vec<String>,
        /// A finalize action the loop may not take.
        #[arg(long, value_parser = ACTS)]
        withhold: Vec<String>,
        /// The loop may open issues.
        #[arg(long)]
        issues: bool,
        /// A protection the loop may lift.
        #[arg(long)]
        unprotect: Vec<String>,
        /// The loop may edit CI.
        #[arg(long)]
        ci_editable: bool,
        /// The needs to select.
        #[arg(long, num_args = 1..)]
        select: Vec<String>,
        /// Record the needs.
        #[arg(long)]
        record: bool,
        /// The needs to apply.
        #[arg(long, num_args = 1..)]
        apply: Vec<String>,
        /// Check the recorded needs.
        #[arg(long)]
        check: bool,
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
            | Cmd::Status { json, .. }
            | Cmd::Needs { json, .. } => json,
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
            grant,
            local_grant,
            withhold,
            issues,
            existing_pr,
            unprotect,
            stop,
            ..
        } => render::run(
            ctx,
            &render::Options {
                goal,
                carrier: *carrier,
                limit: *limit,
                branch: branch.as_deref(),
                flags: Flags {
                    grants: grant,
                    local_grants: local_grant,
                    withhold,
                    issues: *issues,
                    unprotect,
                },
                existing_pr: existing_pr.as_deref(),
                stops: stop,
            },
        ),
        Cmd::Needs {
            goal,
            grant,
            local_grant,
            withhold,
            issues,
            unprotect,
            ci_editable,
            select,
            record,
            apply,
            check,
            ..
        } => needs::run(
            ctx,
            &needs::Options {
                goal,
                flags: Flags {
                    grants: grant,
                    local_grants: local_grant,
                    withhold,
                    issues: *issues,
                    unprotect,
                },
                ci_editable: *ci_editable,
                select,
                record: *record,
                apply,
                check: *check,
            },
        ),
        Cmd::Start {
            goal,
            session,
            rebind,
            unprotect,
            ..
        } => session::start(
            ctx,
            &session::StartOptions {
                goal,
                session: session.as_deref(),
                rebind: *rebind,
                unprotect,
            },
        ),
        Cmd::Check { goal, .. } => check::run(ctx, goal),
        Cmd::Pause { goal, wake, .. } => session::pause(ctx, goal, wake),
        Cmd::Resume { goal, .. } => session::resume(ctx, goal),
        Cmd::Status { goal, .. } => session::status(ctx, goal.as_deref()),
    }
}
