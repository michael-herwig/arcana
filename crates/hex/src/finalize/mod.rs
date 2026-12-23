//! `hex finalize`: pre-flight, backup ref, re-entry, recompose, series check, forge and git.

mod backup;
mod common;
mod forge_info;
mod gitpass;
mod preflight;
mod route;
mod verify;

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use serde_json::{Value, json};

use crate::cli::Ctx;
use crate::envelope::Outcome;
use crate::py::shlex_quote;
use common::{Res, Usage, text_of};

/// How a series is recomposed.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Step {
    Rebase,
    Reset,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Self::Rebase => "rebase",
            Self::Reset => "reset",
        }
    }
}

/// Arguments of `hex finalize`.
#[derive(Debug, ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Check the branch is ready to finalize.
    #[command(infer_long_args = true)]
    Preflight {
        /// The branch to land on.
        #[arg(long)]
        target: Option<String>,
        /// The remote to compare against.
        #[arg(long, default_value = "origin")]
        remote: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Create the backup ref that marks a finalize in flight.
    #[command(infer_long_args = true)]
    Arm {
        /// The branch to arm; the checked-out branch when omitted.
        #[arg(long)]
        branch: Option<String>,
        /// The branch to land on.
        #[arg(long)]
        target: Option<String>,
        /// The remote to compare against.
        #[arg(long, default_value = "origin")]
        remote: String,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Rename the backup ref so it no longer marks a finalize in flight.
    #[command(infer_long_args = true)]
    Inert {
        /// The branch to release; the checked-out branch when omitted.
        #[arg(long)]
        branch: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Say which step a finalize re-enters at.
    #[command(infer_long_args = true)]
    Route {
        /// The remote to compare against.
        #[arg(long, default_value = "origin")]
        remote: String,
        /// The full-suite result.
        #[arg(long)]
        full_suite: Option<String>,
        /// The pushed commit whose gate this session passed.
        #[arg(long)]
        gate_passed: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Rebase or reset the series onto a base.
    #[command(infer_long_args = true)]
    Recompose {
        /// How to recompose.
        #[arg(value_enum)]
        step: Step,
        /// The commit to recompose onto.
        #[arg(long)]
        onto: String,
        /// The merge base to rebase from.
        #[arg(long)]
        merge_base: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Check the recomposed series against the original tree.
    #[command(infer_long_args = true)]
    VerifySeries {
        /// The branch to land on.
        #[arg(long)]
        target: Option<String>,
        /// The tree the series must equal.
        #[arg(long)]
        tree: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Read the forge: pull request, checks, permissions.
    #[command(infer_long_args = true)]
    Forge {
        /// Only the reads, never a write.
        #[arg(long)]
        reads: bool,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Run one allowed git command.
    #[command(infer_long_args = true)]
    Git {
        /// The git arguments, passed through after the allow-list check.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        argv: Vec<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

impl Args {
    /// True when the leaf command was given `--json`.
    pub(crate) fn json(&self) -> bool {
        match self.cmd {
            Cmd::Preflight { json, .. }
            | Cmd::Arm { json, .. }
            | Cmd::Inert { json, .. }
            | Cmd::Route { json, .. }
            | Cmd::Recompose { json, .. }
            | Cmd::VerifySeries { json, .. }
            | Cmd::Forge { json, .. }
            | Cmd::Git { json, .. } => json,
        }
    }
}

/// The verb's name as the spine prints it after `finalize `.
fn verb_name(cmd: &Cmd) -> &'static str {
    match cmd {
        Cmd::Preflight { .. } => "preflight",
        Cmd::Arm { .. } => "arm",
        Cmd::Inert { .. } => "inert",
        Cmd::Route { .. } => "route",
        Cmd::Recompose { .. } => "recompose",
        Cmd::VerifySeries { .. } => "verify-series",
        Cmd::Forge { .. } => "forge",
        Cmd::Git { .. } => "git",
    }
}

fn halt_lines(res: &Res) -> Option<Vec<String>> {
    let halt = res
        .get("halt")
        .filter(|h| h.as_object().is_some_and(|o| !o.is_empty()))?;
    Some(vec![text_of(halt.get("error")), text_of(halt.get("fix"))])
}

/// The text-mode lines of a result, as `_lines` builds them.
fn lines(res: &Res) -> Vec<String> {
    if let Some(found) = halt_lines(res) {
        return found;
    }
    if let Some(reason) = res.get("refused").and_then(Value::as_str) {
        return vec![format!("refused: {reason}")];
    }
    let get = |key: &str| text_of(res.get(key));
    match text_of(res.get("command")).as_str() {
        "finalize preflight" => {
            let pin = res
                .get("pin")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .unwrap_or("none");
            vec![format!(
                "preflight ok: {} onto {} ({}), rung {}, pin {pin}",
                get("branch"),
                get("target"),
                get("target_source"),
                get("rung"),
            )]
        }
        "finalize route" => {
            let step = res
                .get("step")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("-");
            let gate = if res.get("gate_required") == Some(&json!(true)) {
                "required"
            } else {
                "passed this session"
            };
            vec![format!("start {}, step {step}, gate {gate}", get("start"))]
        }
        "finalize verify-series" => res
            .get("checks")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |checks| checks.iter().map(check_line).collect()),
        "finalize forge" => forge_lines(res),
        "finalize git" => git_failure(res),
        "finalize arm" => vec![format!("armed {} at {}", get("ref"), get("sha"))],
        "finalize inert" => vec![if res.get("changed") == Some(&json!(true)) {
            get("command_line")
        } else {
            "no armed ref: nothing to release".to_owned()
        }],
        other => vec![match res.get("skipped").and_then(Value::as_str) {
            Some(why) => format!("{other} skipped: {why}"),
            None => format!("{other} ok"),
        }],
    }
}

/// The one stdout line after a failed text-mode git, which never exits 1 silently.
fn git_failure(res: &Res) -> Vec<String> {
    if res.get("ok") == Some(&json!(true)) {
        return Vec::new();
    }
    let sub = res
        .get("argv")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .map_or_else(String::new, |v| text_of(Some(v)));
    vec![format!("Error: git {sub} exited {}", get_code(res))]
}

fn get_code(res: &Res) -> String {
    text_of(res.get("git_exit"))
}

fn check_line(check: &Value) -> String {
    let verdict = match check.get("passed") {
        Some(Value::Bool(true)) => "ok",
        Some(Value::Bool(false)) => "FAIL",
        _ => "skipped",
    };
    let warning = if check.get("warning") == Some(&json!(true)) {
        " (warning)"
    } else {
        ""
    };
    let detail = check
        .get("detail")
        .and_then(Value::as_str)
        .filter(|d| !d.is_empty())
        .map_or_else(String::new, |d| format!(": {d}"));
    format!("{} {verdict}{warning}{detail}", text_of(check.get("id")))
}

fn forge_lines(res: &Res) -> Vec<String> {
    let forge = res.get("forge");
    let probe = res.get("probe");
    let at = |value: Option<&Value>, key: &str| text_of(value.and_then(|v| v.get(key)));
    let mut out = vec![format!(
        "forge {} ({}), cli {}, authenticated {}",
        at(forge, "forge"),
        at(forge, "source"),
        at(probe, "cli"),
        at(probe, "authenticated"),
    )];
    if let Some(commands) = res.get("commands").and_then(Value::as_object) {
        for (act, argv) in commands {
            let words: Vec<String> = argv.as_array().map_or_else(Vec::new, |a| {
                a.iter().map(|w| shlex_quote(&text_of(Some(w)))).collect()
            });
            out.push(format!("{act}: {}", words.join(" ")));
        }
    }
    out
}

/// A verb's answer as an outcome: a usage error is exit 2, else the exit follows `ok`.
fn finish(name: &str, answer: Result<Res, Usage>) -> Outcome {
    match answer {
        Ok(res) => {
            let text = lines(&res);
            Outcome::envelope(res, text)
        }
        Err(Usage(message)) => {
            let mut res = Res::new();
            res.insert("ok".into(), json!(false));
            res.insert("command".into(), json!(format!("finalize {name}")));
            res.insert("usage".into(), json!(true));
            res.insert("error".into(), json!(message));
            Outcome::envelope_with(res, vec![format!("Error: {message}")], 2)
        }
    }
}

/// Runs `hex finalize`.
pub(crate) fn run(ctx: &Ctx, args: &Args) -> Outcome {
    let root = ctx.root();
    let name = verb_name(&args.cmd);
    match &args.cmd {
        Cmd::Preflight { target, remote, .. } => {
            finish(name, preflight::preflight(root, target.as_deref(), remote))
        }
        Cmd::Route {
            remote,
            full_suite,
            gate_passed,
            ..
        } => finish(
            name,
            route::route(root, remote, full_suite.as_deref(), gate_passed.as_deref()),
        ),
        Cmd::VerifySeries { target, tree, .. } => finish(
            name,
            verify::verify_series(root, target.as_deref(), tree.as_deref()),
        ),
        Cmd::Forge { reads, .. } => finish(name, Ok(forge_info::forge_info(root, *reads))),
        Cmd::Arm {
            branch,
            target,
            remote,
            ..
        } => finish(
            name,
            backup::arm(root, branch.as_deref(), target.as_deref(), remote),
        ),
        Cmd::Inert { branch, .. } => finish(name, backup::inert(root, branch.as_deref())),
        Cmd::Recompose {
            step,
            onto,
            merge_base,
            ..
        } => finish(
            name,
            gitpass::recompose(root, step.name(), onto, merge_base.as_deref()),
        ),
        Cmd::Git { argv, json, .. } => {
            let res = gitpass::passthrough(root, argv, *json);
            let code = if res.contains_key("refused") {
                2
            } else {
                u8::from(res.get("ok") != Some(&json!(true)))
            };
            let text = lines(&res);
            Outcome::envelope_with(res, text, code)
        }
    }
}
