//! `hex review`: review range, seat inputs, deterministic gates, finding ledger, verdict.

mod add;
mod anchor;
mod deps;
mod findings;
mod gates;
mod gitio;
mod ident;
mod ledger;
mod partition;
mod pyast;
mod range;
mod secrets;
mod symbol;
mod testgate;
#[cfg(test)]
pub(crate) mod testutil;
mod verdict;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};

use serde_json::{Map, Value};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::report::Refusal;

/// The review tiers.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Tier {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

/// The gate result a verdict records.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Gate {
    Green,
    Red,
    None,
}

/// The convergence a verdict records.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Convergence {
    Converged,
    Unconverged,
    None,
}

/// The range a review covers: a head ref, or the working tree.
#[derive(Debug, ClapArgs)]
struct Range {
    /// Review up to this ref.
    #[arg(long, group = "range")]
    head: Option<String>,
    /// Review the working tree.
    #[arg(long, group = "range")]
    worktree: bool,
}

/// Checks a `NAME=ran` or `NAME=skipped:<reason>` source spec.
fn source_spec(spec: &str) -> Result<String, String> {
    let (name, rest) = spec.split_once('=').unwrap_or((spec, ""));
    let mut chars = name.chars();
    let name_ok = (1..=61).contains(&name.chars().count())
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c));
    if name_ok && (rest == "ran" || rest.starts_with("skipped:")) {
        Ok(spec.to_owned())
    } else {
        Err("expected NAME=ran or NAME=skipped:<reason>".to_owned())
    }
}

/// Arguments of `hex review`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Resolve the review range.
    #[command(infer_long_args = true, allow_negative_numbers = true)]
    Anchor {
        #[command(flatten)]
        range: Range,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The base ref.
        #[arg(long)]
        base: Option<String>,
        /// The anchor commit.
        #[arg(long)]
        anchor: Option<String>,
        /// What to use when no anchor resolves.
        #[arg(long)]
        fallback: Option<String>,
        /// This is a fix round.
        #[arg(long)]
        fix_round: bool,
        /// The finding ledger.
        #[arg(long)]
        ledger: Option<String>,
        /// The review call number.
        #[arg(long)]
        call: Option<i64>,
    },
    /// Split the diff into seat inputs.
    #[command(infer_long_args = true)]
    Partition {
        #[command(flatten)]
        range: Range,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The base ref.
        #[arg(long)]
        base: String,
        /// A seat and the paths it reads, as several comma-separated globs; without a glob it reads
        /// the whole range. Repeat the flag for another seat.
        #[arg(long, value_name = "NAME[=GLOB,GLOB]")]
        seat: Vec<String>,
    },
    /// Run the deterministic gates.
    #[command(infer_long_args = true)]
    Gates {
        #[command(flatten)]
        range: Range,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The base ref.
        #[arg(long)]
        base: String,
    },
    /// Merge duplicate findings.
    #[command(infer_long_args = true)]
    Dedup {
        #[command(flatten)]
        range: Range,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The findings file.
        #[arg(long)]
        findings: String,
    },
    /// Add a round of findings to the ledger.
    #[command(infer_long_args = true, allow_negative_numbers = true)]
    Add {
        #[command(flatten)]
        range: Range,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The finding ledger.
        #[arg(long)]
        ledger: Option<String>,
        /// The review call number.
        #[arg(long)]
        call: i64,
        /// The round number.
        #[arg(long)]
        round: i64,
        /// The findings file, or - for stdin. A finding is the same as an earlier one when its
        /// fingerprint is: file, symbol, class and anchor, or the summary when there is no anchor.
        /// To report one again, pipe its record from `review ledger --json` unchanged.
        #[arg(long)]
        findings: String,
        /// The base ref.
        #[arg(long)]
        base: Option<String>,
    },
    /// Grade, defer, drop, close or reset ledger entries.
    #[command(infer_long_args = true)]
    Ledger {
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The finding ledger.
        #[arg(long)]
        ledger: Option<String>,
        /// Grades to apply; a gate finding takes none below its entry severity.
        #[arg(long, num_args = 1.., value_name = "FP=SEVERITY")]
        grade: Vec<String>,
        /// Findings to defer.
        #[arg(long, num_args = 1.., value_name = "FP")]
        defer: Vec<String>,
        /// Findings to drop; a gate finding is refused.
        #[arg(long, num_args = 1.., value_name = "FP")]
        drop: Vec<String>,
        /// Findings a re-check found fixed, of any call; a gate finding needs a later gate run
        /// that did not report it.
        #[arg(long, num_args = 1.., value_name = "FP")]
        fixed: Vec<String>,
        /// Clear the ledger.
        #[arg(long)]
        reset: bool,
    },
    /// The verdict of a round.
    #[command(infer_long_args = true, allow_negative_numbers = true)]
    Verdict {
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
        /// The finding ledger.
        #[arg(long)]
        ledger: Option<String>,
        /// The review call number.
        #[arg(long)]
        call: i64,
        /// The round number.
        #[arg(long)]
        round: i64,
        /// The review tier.
        #[arg(long, value_enum)]
        tier: Option<Tier>,
        /// The gate result.
        #[arg(long, value_enum, default_value = "none")]
        gate: Gate,
        /// The convergence result.
        #[arg(long, value_enum, default_value = "none")]
        convergence: Convergence,
        /// How many sources completed a review, the adversary included.
        #[arg(long, default_value_t = 1)]
        sources_completed: i64,
        /// An adversary source: NAME=ran or NAME=skipped:<reason>.
        #[arg(long, value_parser = source_spec)]
        adversary: Vec<String>,
        /// A finder source: NAME=ran or NAME=skipped:<reason>.
        #[arg(long, value_parser = source_spec)]
        finder: Vec<String>,
        /// The plan whose review block records the verdict.
        #[arg(long)]
        plan: Option<String>,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Anchor { json, .. }
            | Cmd::Partition { json, .. }
            | Cmd::Gates { json, .. }
            | Cmd::Dedup { json, .. }
            | Cmd::Add { json, .. }
            | Cmd::Ledger { json, .. }
            | Cmd::Verdict { json, .. } => json,
        }
    }
}

/// A verb's answer: its result and text lines, or its refusal.
fn answer(
    command: &str,
    res: Result<Map<String, Value>, Refusal>,
    lines: fn(&Map<String, Value>) -> Vec<String>,
) -> Outcome {
    match res {
        Ok(res) => {
            let text = lines(&res);
            Outcome::envelope(res, text)
        }
        Err(refusal) => refusal.outcome(command),
    }
}

/// Runs `hex review`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    match &args.cmd {
        Cmd::Anchor {
            range,
            base,
            anchor,
            fallback,
            fix_round,
            ledger,
            call,
            ..
        } => {
            let opts = anchor::Opts {
                head: range.head.as_deref(),
                worktree: range.worktree,
                base: base.as_deref(),
                anchor: anchor.as_deref(),
                fallback: fallback.as_deref(),
                fix_round: *fix_round,
                ledger: ledger.as_deref(),
                call: *call,
            };
            let res = anchor::anchor(ctx.root(), &opts);
            answer("review anchor", res, anchor::anchor_lines)
        }
        Cmd::Partition {
            range, base, seat, ..
        } => {
            let opts = partition::Opts {
                head: range.head.as_deref(),
                worktree: range.worktree,
                base,
                seats: seat,
            };
            let res = partition::partition(ctx.root(), &opts);
            answer("review partition", res, partition::partition_lines)
        }
        Cmd::Dedup {
            range, findings, ..
        } => {
            let opts = findings::Opts {
                head: range.head.as_deref(),
                worktree: range.worktree,
                findings,
            };
            let res = findings::run(ctx.root(), &opts, &|| ctx.read_stdin());
            answer("review dedup", res, findings::dedup_lines)
        }
        Cmd::Add {
            range,
            ledger: key,
            call,
            round,
            findings,
            base,
            ..
        } => {
            let opts = add::Opts {
                head: range.head.as_deref(),
                worktree: range.worktree,
                ledger: key.as_deref(),
                call: *call,
                round: *round,
                findings,
                base: base.as_deref(),
            };
            let res = add::run(ctx.root(), &opts, &|| ctx.read_stdin());
            answer("review add", res, add::add_lines)
        }
        Cmd::Ledger {
            ledger: key,
            grade,
            defer,
            drop,
            fixed,
            reset,
            ..
        } => {
            let opts = ledger::Opts {
                ledger: key.as_deref(),
                grade,
                defer,
                drop,
                fixed,
                reset: *reset,
            };
            let res = ledger::run(ctx.root(), &opts);
            answer("review ledger", res, ledger::ledger_lines)
        }
        Cmd::Gates { range, base, .. } => {
            let opts = gates::Opts {
                head: range.head.as_deref(),
                worktree: range.worktree,
                base,
            };
            let res = gates::gates(ctx.root(), &opts);
            answer("review gates", res, gates::gates_lines)
        }
        Cmd::Verdict { .. } => run_verdict(ctx, &args.cmd),
    }
}

/// Runs `hex review verdict`.
fn run_verdict(ctx: &Ctx, cmd: &Cmd) -> Outcome {
    let Cmd::Verdict {
        ledger,
        call,
        round,
        tier,
        gate,
        convergence,
        sources_completed,
        adversary,
        finder,
        plan,
        ..
    } = cmd
    else {
        return Outcome::defect("review verdict");
    };
    let opts = verdict::Opts {
        ledger: ledger.as_deref(),
        call: *call,
        round: *round,
        tier: *tier,
        gate: *gate,
        convergence: *convergence,
        sources_completed: *sources_completed,
        adversary,
        finder,
        plan: plan.as_deref(),
    };
    let res = verdict::run(ctx.root(), &opts);
    answer("review verdict", res, verdict::verdict_lines)
}

#[cfg(test)]
mod tests {
    use super::source_spec;

    #[test]
    fn a_source_spec_is_a_name_and_ran_or_skipped_with_a_reason() {
        for good in ["a=ran", "x1._:-y=skipped:no time", "A=skipped:"] {
            assert_eq!(source_spec(good).as_deref(), Ok(good));
        }
        for bad in ["", "=ran", "a", "a=done", "-a=ran", "a b=ran", "a=Ran"] {
            assert!(source_spec(bad).is_err(), "{bad}");
        }
        assert!(source_spec(&format!("{}=ran", "a".repeat(62))).is_err());
        assert!(source_spec(&format!("{}=ran", "a".repeat(61))).is_ok());
    }
}
