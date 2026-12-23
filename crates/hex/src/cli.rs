//! Command line: `hex [--root DIR] <verb> [args] [--json]`. Dispatch only:
//! every verb lives in its own module and answers with an [`Outcome`].

use std::ffi::OsString;
use std::io::{self, Read};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, OnceLock, PoisonError};

use clap::{Parser, Subcommand};

use crate::envelope::{self, EXIT_PANIC, Outcome};
use crate::py::resolve;
use crate::{
    agents, brief, config, consent, doctor, finalize, goal, guard, handoff, invocation, kb, plan,
    queue, retro, review, state, status, statusline, track, version, width, worktree,
};
use crate::{console, hook, mcp};

/// Project state for the hex agent skills.
#[derive(Debug, Parser)]
// argparse accepts unambiguous `--long` prefixes and has no `help` verb.
#[command(
    name = "hex",
    version,
    infer_long_args = true,
    disable_help_subcommand = true
)]
struct Cli {
    /// Project root; defaults to the project containing the working directory.
    #[arg(long, value_name = "DIR")]
    root: Option<PathBuf>,
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Debug, Subcommand)]
enum Verb {
    /// Report the project's hex state.
    #[command(infer_long_args = true)]
    Status {
        /// An `/hex-architect` dossier to check.
        #[arg(long, value_name = "PATH")]
        dossier: Option<String>,
        /// Tier the dossier is checked against; applies only with --dossier.
        #[arg(long, value_name = "TIER", value_parser = ["auto", "low", "medium", "high", "xhigh", "max"])]
        tier: Option<String>,
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Record checks.
    Kb(kb::Args),
    /// Worker agent definitions.
    Agents(agents::Args),
    /// Resolve and check the Preferences block.
    Config(config::Args),
    /// Lint, transition and graph a plan.
    Plan(plan::Args),
    /// The derived worker width of a phase.
    Width(width::Args),
    /// Pre-flight, backup ref, re-entry, recompose, series check, forge, git.
    Finalize(finalize::Args),
    /// Sandbox, git version, forge login, permissions, ignore rules, pointers, driver, guard.
    Doctor(doctor::Args),
    /// Pipeline worktrees: add, commit, merge-order, reap.
    Worktree(worktree::Args),
    /// Check a step's preconditions from git and print its brief.
    Brief(brief::Args),
    /// What is ready now, from git and the plan.
    Next(brief::NextArgs),
    /// Goal loop: render the paste, start, check, pause, resume, status.
    Goal(goal::Args),
    /// The closing block: state token, decision, evidence counts.
    Handoff(handoff::Args),
    /// Review range, seat inputs, deterministic gates, finding ledger, verdict.
    Review(review::Args),
    /// The friction inbox and ledger.
    Retro(retro::Args),
    /// The decision queue of a goal loop: raise, classify, answer, apply, check.
    Queue(queue::Args),
    /// The report file each track of a goal loop keeps for the meta.
    Track(track::Args),
    /// Check the human's signed answer to a decision: verify, log.
    Consent(consent::Args),
    /// The client's status line command; also records spend.
    Statusline(statusline::Args),
    /// The `PreToolUse` and Stop hook.
    Guard(guard::Args),
    /// Print the version and contract number.
    Version(version::Args),
    /// Serve the MCP tools and the session console.
    #[command(infer_long_args = true)]
    Mcp(mcp::Args),
    /// Command-hook path to the session console.
    Hook(hook::Args),
    /// The gate daemon: pairing, signing and relay for a human's browser.
    #[command(disable_help_flag = true, disable_version_flag = true)]
    Gate {
        /// The gate's own command line; `hex gate --help` lists it.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Check the directives of records.
    #[command(infer_long_args = true)]
    Lint {
        /// Record files to check.
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
        /// Print one JSON document instead of text lines.
        #[arg(long)]
        json: bool,
    },
    /// Anything else: an unknown verb.
    #[command(external_subcommand)]
    Unknown(Vec<OsString>),
}

/// The `--root` value as given, the project root (found on first use) and stdin.
pub(crate) struct Ctx {
    root_arg: Option<PathBuf>,
    root: OnceLock<PathBuf>,
    stdin: Mutex<Box<dyn Read + Send>>,
}

impl Ctx {
    /// A context for `root_arg` (the `--root` value, `None` when absent) reading `stdin`.
    pub(crate) fn new(root_arg: Option<PathBuf>, stdin: Box<dyn Read + Send>) -> Self {
        Self {
            root_arg,
            root: OnceLock::new(),
            stdin: Mutex::new(stdin),
        }
    }

    /// The directory a search starts from: `--root` resolved like Python's
    /// non-strict `Path.resolve()`, else the working directory. Never fails.
    #[must_use]
    pub(crate) fn start_dir(&self) -> PathBuf {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        match &self.root_arg {
            Some(arg) => resolve(&cwd.join(arg)),
            None => cwd,
        }
    }

    /// The project root: the resolved `--root`, else the default root for the
    /// working directory. Computed on first use.
    #[must_use]
    pub(crate) fn root(&self) -> &Path {
        self.root.get_or_init(|| match &self.root_arg {
            Some(_) => self.start_dir(),
            None => state::project_root(&self.start_dir()),
        })
    }

    /// The `--root` value as an error message when it names no directory.
    ///
    /// # Errors
    /// The `Error: --root <dir> is not a directory` line.
    pub(crate) fn check_root(&self) -> Result<(), String> {
        match &self.root_arg {
            Some(_) if !self.start_dir().is_dir() => Err(format!(
                "Error: --root {} is not a directory",
                self.start_dir().display()
            )),
            _ => Ok(()),
        }
    }

    /// Everything stdin holds; later calls see what is left.
    ///
    /// # Errors
    /// The read error.
    pub(crate) fn read_stdin(&self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut stdin = self.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        stdin.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

/// Parses `args` (including the program name), runs the verb and returns the
/// process exit code: 0 ok, 1 finding or refusal, 2 usage error, 101 panic,
/// 141 closed stdout.
pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    // The daemon keeps the default panic hook for its whole life, so it skips the silencing below.
    if args.get(1).is_some_and(|word| word == "gate") {
        return run_gate(args.into_iter().skip(2));
    }
    // The default hook prints a backtrace banner; the contract is one stderr line.
    let previous = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let caught = panic::catch_unwind(AssertUnwindSafe(|| dispatch(args)));
    panic::set_hook(previous);
    caught.unwrap_or_else(|_| {
        envelope::warn(&format!(
            "Error: internal error in hex {}",
            env!("CARGO_PKG_VERSION")
        ));
        ExitCode::from(EXIT_PANIC)
    })
}

/// `hex gate <args>`: the gate daemon's own command line.
fn run_gate(args: impl Iterator<Item = OsString>) -> ExitCode {
    crate::gate_daemon::cli::run(std::iter::once(OsString::from("hex gate")).chain(args))
}

/// argparse lets a repeated flag or option replace the earlier one (`--json
/// --json`, `--onto a --onto b`); clap refuses it unless every command says so.
fn argparse_like(command: clap::Command) -> clap::Command {
    command
        .args_override_self(true)
        .mut_subcommands(argparse_like)
}

fn parse(args: Vec<OsString>) -> Result<Cli, clap::Error> {
    let matches =
        argparse_like(<Cli as clap::CommandFactory>::command()).try_get_matches_from(args)?;
    <Cli as clap::FromArgMatches>::from_arg_matches(&matches)
}

/// Whether the first word after the program and any `--root` is `retro`.
fn is_retro(args: &[OsString]) -> bool {
    let mut words = args.iter().skip(1);
    while let Some(word) = words.next() {
        if word == "--root" {
            words.next();
        } else if !word.to_string_lossy().starts_with("--root=") {
            return word == "retro";
        }
    }
    false
}

/// The subcommands `retro.py` offers, as its `invalid choice` error lists them.
const RETRO_COMMANDS: [&str; 8] = [
    "where", "read", "capture", "mine", "fold", "import", "route", "selftest",
];

/// The text of a `retro` usage error as `retro.py`'s argparse words it, without the `Error: ` prefix.
fn retro_usage_message(error: &clap::Error) -> String {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let strings = |kind| match error.get(kind) {
        Some(ContextValue::String(one)) => vec![one.clone()],
        Some(ContextValue::Strings(many)) => many.clone(),
        _ => Vec::new(),
    };
    // `--kind <KIND>` is argparse's `--kind`; a positional `<DECISIONS>` is its `decisions`.
    let name = |raw: &str| {
        let word = raw.split_whitespace().next().unwrap_or_default();
        word.strip_prefix('<')
            .and_then(|w| w.strip_suffix('>'))
            .map_or_else(|| word.to_owned(), str::to_lowercase)
    };
    let quoted = |items: &[String]| {
        items
            .iter()
            .map(|item| crate::py::repr(item))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let arg = strings(ContextKind::InvalidArg);
    let first_arg = arg.first().map_or_else(String::new, |a| name(a));
    match error.kind() {
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand | ErrorKind::MissingSubcommand => {
            "the following arguments are required: command".to_owned()
        }
        ErrorKind::MissingRequiredArgument => format!(
            "the following arguments are required: {}",
            arg.iter().map(|a| name(a)).collect::<Vec<_>>().join(", ")
        ),
        ErrorKind::InvalidValue => {
            let value = strings(ContextKind::InvalidValue);
            match value.first().filter(|v| !v.is_empty()) {
                None => format!("argument {first_arg}: expected one argument"),
                Some(value) => format!(
                    "argument {first_arg}: invalid choice: {} (choose from {})",
                    crate::py::repr(value),
                    quoted(&strings(ContextKind::ValidValue))
                ),
            }
        }
        ErrorKind::ValueValidation => {
            let value = strings(ContextKind::InvalidValue);
            let value = value.first().map_or("", String::as_str);
            format!(
                "argument {first_arg}: invalid float value: {}",
                crate::py::repr(value)
            )
        }
        ErrorKind::InvalidSubcommand => {
            let word = strings(ContextKind::InvalidSubcommand);
            let commands = RETRO_COMMANDS.map(str::to_owned);
            format!(
                "argument command: invalid choice: {} (choose from {})",
                crate::py::repr(word.first().map_or("", String::as_str)),
                quoted(&commands)
            )
        }
        ErrorKind::UnknownArgument => format!("unrecognized arguments: {}", arg.join(" ")),
        _ => {
            let text = error.to_string();
            let what = text.lines().next().unwrap_or_default();
            what.strip_prefix("error: ").unwrap_or(what).to_owned()
        }
    }
}

fn dispatch(args: Vec<OsString>) -> ExitCode {
    let retro = is_retro(&args);
    let cli = match parse(args) {
        Ok(cli) => cli,
        Err(error) if retro && error.use_stderr() => {
            // `hex retro` keeps retro.py's usage error, one `Error:` line on stderr (C-2909).
            envelope::warn(&format!("Error: {}", retro_usage_message(&error)));
            return ExitCode::from(2);
        }
        Err(error) => {
            // Printing can only fail on a closed stream; the exit code still stands.
            let _ = error.print();
            return ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(2));
        }
    };
    #[cfg(debug_assertions)]
    assert!(
        std::env::var_os("HEX_TEST_PANIC").is_none_or(|value| value.is_empty()),
        "HEX_TEST_PANIC is set"
    );
    if let Verb::Unknown(words) = &cli.verb {
        return unknown_verb(words);
    }
    let ctx = Ctx::new(cli.root, Box::new(io::stdin()));
    // `retro` and `guard` take no project from the user; `version` needs none;
    // `statusline` runs wherever the client runs it and never fails.
    if !matches!(
        cli.verb,
        Verb::Retro(_) | Verb::Guard(_) | Verb::Version(_) | Verb::Statusline(_)
    ) && let Err(message) = ctx.check_root()
    {
        envelope::warn(&message);
        return ExitCode::from(2);
    }
    // The server and the hook own their stdout, so they bypass the envelope.
    let verb = match cli.verb {
        Verb::Mcp(args) => return mcp::run(&args, ctx.root()),
        Verb::Hook(args) => return hook::run(&args, ctx.root()),
        Verb::Gate { args } => return run_gate(args.into_iter()),
        verb => verb,
    };
    let (outcome, json) = run_verb(&ctx, verb);
    envelope::emit(&outcome, json)
}

/// Runs the verb; the flag says whether `--json` was given.
fn run_verb(ctx: &Ctx, verb: Verb) -> (Outcome, bool) {
    match verb {
        Verb::Status {
            dossier,
            tier,
            json,
        } => (
            status::status(ctx.root(), dossier.as_deref(), tier.as_deref()),
            json,
        ),
        Verb::Kb(args) => (kb::run(ctx, &args), args.json()),
        Verb::Agents(args) => (agents::run(ctx, &args), args.json()),
        Verb::Config(args) => (config::run(ctx, &args), args.json()),
        Verb::Plan(args) => (plan::run(ctx, &args), args.json()),
        Verb::Width(args) => (width::run(ctx, &args), args.json()),
        Verb::Finalize(args) => (finalize::run(ctx, &args), args.json()),
        Verb::Doctor(args) => (doctor::run(ctx, &args), args.json()),
        Verb::Worktree(args) => (worktree::run(ctx, &args), args.json()),
        Verb::Brief(args) => (brief::run(ctx, &args), args.json()),
        Verb::Next(args) => (brief::run_next(ctx, &args), args.json()),
        Verb::Goal(args) => (goal::run(ctx, &args), args.json()),
        Verb::Handoff(args) => (handoff::run(ctx, &args), args.json()),
        Verb::Review(args) => (review::run(ctx, &args), args.json()),
        Verb::Retro(args) => (retro::run(ctx, &args), false),
        Verb::Queue(args) => (queue::run(ctx, &args), args.json()),
        Verb::Track(args) => (track::run(ctx, &args), args.json()),
        Verb::Consent(args) => (consent::run(ctx, &args), args.json()),
        Verb::Statusline(args) => (statusline::run(ctx, &args), false),
        Verb::Guard(args) => (guard::run(ctx, &args), false),
        Verb::Version(args) => (version::run(&args), args.json),
        Verb::Lint { paths, json } => {
            let out = console::render::run_lint(ctx.root(), &paths, json);
            (
                Outcome::Raw {
                    stdout: out.stdout,
                    code: out.code,
                },
                false,
            )
        }
        // Handled before the context exists.
        Verb::Unknown(_) => (Outcome::defect("unknown"), false),
        // Handled in `dispatch`: these verbs own their stdout.
        Verb::Mcp(_) => (Outcome::defect("mcp"), false),
        Verb::Hook(_) => (Outcome::defect("hook"), false),
        Verb::Gate { .. } => (Outcome::defect("gate"), false),
    }
}

/// The two stderr lines of a verb the binary lacks: exit 2, empty stdout.
fn unknown_verb(words: &[OsString]) -> ExitCode {
    let name = words
        .first()
        .map_or_else(String::new, |word| word.to_string_lossy().into_owned());
    envelope::warn(&format!(
        "Error: unknown command '{name}' for {}",
        version::line()
    ));
    envelope::warn(&format!(
        "Fix: run `{} --help` for the commands; if a hex skill named this command, run `grim update` so every hex skill pins one version",
        invocation::prefix()
    ));
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn every_verb_of_the_contract_is_registered_and_selftest_is_not() {
        let command = Cli::command();
        let names: Vec<&str> = command
            .get_subcommands()
            .map(clap::Command::get_name)
            .collect();
        for verb in [
            "status",
            "kb",
            "agents",
            "config",
            "plan",
            "width",
            "finalize",
            "doctor",
            "worktree",
            "brief",
            "next",
            "goal",
            "handoff",
            "review",
            "retro",
            "guard",
            "version",
            "queue",
            "track",
            "statusline",
            "gate",
        ] {
            assert!(names.contains(&verb), "{verb} is not registered: {names:?}");
        }
        assert!(!names.contains(&"selftest"));
    }

    #[test]
    fn retro_is_found_after_any_root_flag() {
        let argv = |words: &[&str]| -> Vec<OsString> {
            std::iter::once("hex")
                .chain(words.iter().copied())
                .map(OsString::from)
                .collect()
        };
        assert!(is_retro(&argv(&["retro", "bogus"])));
        assert!(is_retro(&argv(&["--root", "retro2", "retro"])));
        assert!(is_retro(&argv(&["--root=x", "retro"])));
        assert!(!is_retro(&argv(&["--root", "retro"])));
        assert!(!is_retro(&argv(&["kb", "retro"])));
        assert!(!is_retro(&argv(&[])));
    }

    #[test]
    fn argv_surface_parses_as_argparse_does() {
        let parse = |argv: &[&str]| {
            super::parse(
                std::iter::once("hex")
                    .chain(argv.iter().copied())
                    .map(OsString::from)
                    .collect(),
            )
            .is_ok()
        };
        // A repeated flag or option replaces the earlier one, as in argparse.
        assert!(parse(&["kb", "lint", "--json", "--json"]));
        assert!(parse(&["finalize", "git", "--json", "--json", "status"]));
        // Unambiguous long prefixes work on a leaf, as in argparse.
        assert!(parse(&["status", "--dossi", "x.md", "--js"]));
        assert!(parse(&["kb", "lint", "--strict-b", "--json"]));
        assert!(parse(&["agents"]));
        assert!(parse(&[
            "agents", "--json", "render", "--out", "d", "--check"
        ]));
        assert!(parse(&[
            "config",
            "resolve",
            "--announce",
            "--plan",
            "p.md"
        ]));
        assert!(parse(&[
            "finalize",
            "git",
            "push",
            "--force-with-lease",
            "origin"
        ]));
        assert!(parse(&["finalize", "recompose", "reset", "--onto", "main"]));
        assert!(parse(&[
            "worktree",
            "commit",
            "--worktree",
            "w",
            "-m",
            "m",
            "a",
            "b"
        ]));
        assert!(parse(&[
            "width",
            "--items",
            "-1",
            "--cores-per-worker",
            "-0.5"
        ]));
        assert!(parse(&[
            "review", "ledger", "--ledger", "k", "--defer", "a", "b", "--fixed", "c", "d"
        ]));
        assert!(parse(&["goal", "status"]));
        assert!(parse(&["retro", "fold", "d.json", "--wall-min", "-3"]));
        assert!(parse(&[
            "review", "verdict", "--call", "1", "--round", "2", "--finder", "x=ran"
        ]));
        // argparse usage errors.
        assert!(!parse(&["kb"]));
        assert!(!parse(&["agents", "render"]));
        assert!(!parse(&["finalize", "recompose", "merge", "--onto", "x"]));
        assert!(!parse(&["goal", "render"]));
        assert!(!parse(&["goal", "pause", "g.md"]));
        assert!(!parse(&["review", "anchor", "--head", "a", "--worktree"]));
        assert!(!parse(&[
            "review", "verdict", "--call", "1", "--round", "2", "--finder", "bad"
        ]));
        assert!(!parse(&["width", "--kind", "paint"]));
        assert!(!parse(&["retro", "capture", "--kind", "slow"]));
        assert!(!parse(&["--json", "status"]));
    }

    fn parses(argv: &[&str]) -> bool {
        super::parse(
            std::iter::once("hex")
                .chain(argv.iter().copied())
                .map(OsString::from)
                .collect(),
        )
        .is_ok()
    }

    #[test]
    fn the_loop_verbs_take_the_documented_argv() {
        assert!(parses(&["queue", "add", "--file", "q.json", "--json"]));
        assert!(parses(&[
            "queue", "list", "--state", "parked", "--due", "--goal", "g"
        ]));
        assert!(parses(&["queue", "show", "d1"]));
        assert!(parses(&["queue", "classify", "--paths", "a", "b"]));
        assert!(parses(&["queue", "classify", "--range", "a..b"]));
        assert!(parses(&["queue", "classify", "--command", "git push"]));
        assert!(parses(&["queue", "proceed", "d1"]));
        assert!(parses(&["queue", "park", "d1"]));
        assert!(parses(&[
            "queue", "answer", "d1", "--option", "a", "--quote", "q", "--note", "n"
        ]));
        assert!(parses(&["queue", "apply", "d1", "--done"]));
        assert!(parses(&["queue", "withdraw", "d1"]));
        assert!(parses(&["queue", "check", "--range", "a..b"]));
        assert!(parses(&["queue", "ledger"]));
        assert!(parses(&["queue", "ledger", "d1"]));
        assert!(parses(&[
            "track", "open", "g", "T", "--mode", "m", "--plan", "p", "--branch", "b", "--agent",
            "a", "--width", "3"
        ]));
        assert!(parses(&[
            "track",
            "report",
            "g",
            "T",
            "--generation",
            "1",
            "--state",
            "running",
            "--body-file",
            "f"
        ]));
        assert!(parses(&["track", "list", "g", "--json"]));
        assert!(parses(&["statusline"]));
        assert!(parses(&["statusline", "--record"]));
    }

    #[test]
    fn the_loop_verbs_refuse_a_wrong_argv_as_a_usage_error() {
        assert!(!parses(&["queue"]));
        assert!(!parses(&["queue", "classify"]));
        assert!(!parses(&[
            "queue", "classify", "--paths", "a", "--range", "a..b"
        ]));
        assert!(!parses(&["queue", "answer", "d1", "--option", "a"]));
        // The CLI answers as the human and has no credential flag.
        assert!(!parses(&[
            "queue",
            "answer",
            "d1",
            "--option",
            "a",
            "--quote",
            "q",
            "--credential",
            "paired"
        ]));
        assert!(!parses(&["queue", "list", "--state", "bogus"]));
        assert!(!parses(&["track", "open", "g", "T"]));
        assert!(!parses(&[
            "track", "report", "g", "T", "--state", "running"
        ]));
        assert!(!parses(&["statusline", "--no-such-flag"]));
    }

    fn ctx(root: Option<PathBuf>, stdin: &'static [u8]) -> Ctx {
        Ctx::new(root, Box::new(stdin))
    }

    #[test]
    fn root_resolves_the_argument_and_check_root_refuses_a_missing_directory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = resolve(dir.path());
        let here = ctx(Some(base.clone()), b"");
        assert_eq!(here.root(), base);
        assert_eq!(here.root_arg.as_deref(), Some(base.as_path()));
        assert_eq!(here.check_root(), Ok(()));
        let missing = ctx(Some(base.join("a").join("..").join("gone")), b"");
        assert_eq!(
            missing.check_root(),
            Err(format!(
                "Error: --root {} is not a directory",
                base.join("gone").display()
            ))
        );
        assert_eq!(ctx(None, b"").check_root(), Ok(()));
    }

    #[test]
    fn stdin_is_read_once() {
        let given = ctx(None, b"{\"x\":1}");
        assert_eq!(given.read_stdin().expect("read"), b"{\"x\":1}");
        assert_eq!(given.read_stdin().expect("read"), b"");
    }
}
