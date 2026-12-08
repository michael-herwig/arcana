//! `hex queue`: decisions a goal loop raises, classifies and resolves, kept as
//! run files under `<git common dir>/hex/queue/`.

pub mod answer;
pub mod check;
pub mod class;
pub mod fold;
pub mod ledger;
pub mod session;
pub mod source;
pub mod store;
pub mod types;
pub mod verbs;

use clap::{Args as ClapArgs, Subcommand};

use crate::cli::Ctx;
use crate::envelope::Outcome;

/// Arguments of `hex queue`.
#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The queue verb.
    #[command(subcommand)]
    pub cmd: Cmd,
}

/// The verbs of `hex queue`.
#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Raise a decision from a JSON file.
    Add(verbs::add::Args),
    /// List decisions.
    List(verbs::list::Args),
    /// Show one decision with its state, events and ledger.
    Show(verbs::show::Args),
    /// Classify paths, a commit range or a command as one-way or two-way.
    Classify(verbs::classify::Args),
    /// Proceed on a decision's recommendation.
    Proceed(verbs::proceed::Args),
    /// Park a decision and hold what it blocks.
    Park(verbs::park::Args),
    /// Record the human's answer to a decision.
    Answer(verbs::answer::Args),
    /// Apply a due answer: confirm, revert or escalate.
    Apply(verbs::apply::Args),
    /// Withdraw a decision.
    Withdraw(verbs::withdraw::Args),
    /// Check a merge range against the decisions it touches.
    Check(verbs::check::Args),
    /// List the commits resting on a decision.
    Ledger(verbs::ledger::Args),
}

impl Args {
    /// True when the verb was given `--json`.
    #[must_use]
    pub fn json(&self) -> bool {
        match &self.cmd {
            Cmd::Add(a) => a.json,
            Cmd::List(a) => a.json,
            Cmd::Show(a) => a.json,
            Cmd::Classify(a) => a.json,
            Cmd::Proceed(a) => a.json,
            Cmd::Park(a) => a.json,
            Cmd::Answer(a) => a.json,
            Cmd::Apply(a) => a.json,
            Cmd::Withdraw(a) => a.json,
            Cmd::Check(a) => a.json,
            Cmd::Ledger(a) => a.json,
        }
    }
}

/// Runs the queue verb `args` names.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Add(a) => verbs::add::run(ctx, a),
        Cmd::List(a) => verbs::list::run(ctx, a),
        Cmd::Show(a) => verbs::show::run(ctx, a),
        Cmd::Classify(a) => verbs::classify::run(ctx, a),
        Cmd::Proceed(a) => verbs::proceed::run(ctx, a),
        Cmd::Park(a) => verbs::park::run(ctx, a),
        Cmd::Answer(a) => verbs::answer::run(ctx, a),
        Cmd::Apply(a) => verbs::apply::run(ctx, a),
        Cmd::Withdraw(a) => verbs::withdraw::run(ctx, a),
        Cmd::Check(a) => verbs::check::run(ctx, a),
        Cmd::Ledger(a) => verbs::ledger::run(ctx, a),
    }
}
