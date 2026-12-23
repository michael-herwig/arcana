//! `hex worktree`: pipeline worktrees.

use std::path::Path;

use clap::{Args as ClapArgs, Subcommand};
use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;

mod add;
mod cmd;
mod commit;
mod doors;
pub(crate) mod graph;
pub(crate) mod names;
mod order;
mod planfile;
mod reap;
pub(crate) mod steps;

/// Arguments of `hex worktree`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Create or update the worktree of one pipeline.
    #[command(infer_long_args = true)]
    Add {
        /// The plan file.
        plan: String,
        /// The pipeline id.
        pipeline: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Commit only the given paths in a pipeline worktree.
    #[command(infer_long_args = true)]
    Commit {
        /// The pipeline worktree.
        #[arg(long)]
        worktree: String,
        /// The commit message; a second `-m` adds a paragraph, as in git.
        #[arg(short, long, required = true)]
        message: Vec<String>,
        /// The plan step this commit completes.
        #[arg(long)]
        step: Option<String>,
        /// The paths to commit; none for a step that declares no files.
        paths: Vec<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// The order and readiness of the pipeline merges.
    #[command(infer_long_args = true)]
    MergeOrder {
        /// The plan file.
        plan: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Remove merged, clean pipeline worktrees.
    #[command(infer_long_args = true)]
    Reap {
        /// The plan file; every plan when omitted.
        plan: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Add { json, .. }
            | Cmd::Commit { json, .. }
            | Cmd::MergeOrder { json, .. }
            | Cmd::Reap { json, .. } => json,
        }
    }
}

/// Runs `hex worktree`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::MergeOrder { plan, .. } => {
            let res = order::merge_order(ctx.root(), Path::new(plan));
            let lines = order::merge_order_lines(&res);
            Outcome::envelope(res, lines)
        }
        Cmd::Add { plan, pipeline, .. } => {
            let res = add::add(ctx.root(), Path::new(plan), pipeline);
            refusable(res, add::add_lines)
        }
        Cmd::Commit {
            worktree,
            message,
            step,
            paths,
            ..
        } => {
            let res = commit::commit(
                ctx.root(),
                worktree,
                &message.join("\n\n"),
                paths,
                step.as_deref(),
            );
            refusable(res, commit::commit_lines)
        }
        Cmd::Reap { plan, .. } => {
            let res = reap::reap(ctx.root(), plan.as_deref().map(Path::new));
            let lines = reap::reap_lines(&res);
            Outcome::envelope(res, lines)
        }
    }
}

/// An `add` or `commit` answer: the success line, or `<command>: refused: <error>`.
fn refusable(res: Map<String, Value>, ok_lines: fn(&Map<String, Value>) -> Vec<String>) -> Outcome {
    let lines = if res.get("ok") == Some(&Value::Bool(true)) {
        ok_lines(&res)
    } else {
        let text = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        vec![format!("{}: refused: {}", text("command"), text("error"))]
    };
    Outcome::envelope(res, lines)
}
