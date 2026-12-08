//! The `hex gate` command line: the daemon's life, pairing, keys, trust and
//! the audit check, as text or, under `--json`, as one object on stdout.
//!
//! Exit codes: 0 done, 1 refused or a finding, 2 usage, 3 environment.

mod audit;
mod home;
mod lifecycle;
mod pairing;
mod report;
mod status;
mod trust;

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

use crate::gate::invocation;
use clap::error::ErrorKind;
use clap::{Parser, Subcommand};

use home::Home;
use report::{Done, Failure, Hint};

/// The gate daemon: pairing, signing and relay for a human's browser.
#[derive(Debug, Parser)]
#[command(
    name = "hex gate",
    bin_name = "hex gate",
    version,
    arg_required_else_help = true,
    disable_help_subcommand = true
)]
struct Cli {
    /// Print one JSON object on stdout instead of text.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Start the daemon, or find the one that runs.
    Start,
    /// Run the daemon in this process.
    Serve {
        /// Run as the detached daemon `start` spawns.
        #[arg(long)]
        detached: bool,
    },
    /// Drain the running daemon; none running is not a failure.
    Stop,
    /// Show the daemon's state, or what the state files say without it.
    Status,
    /// Pair a browser: open the pairing page, or print a code.
    Pair {
        /// Print a code to type into the browser instead of opening a page.
        #[arg(long)]
        manual: bool,
    },
    /// End the pairing of a browser.
    Unpair(pairing::Unpair),
    /// Manage the signing key.
    #[command(subcommand)]
    Key(KeyCommand),
    /// Manage which key verifiers trust.
    #[command(subcommand)]
    Trust(TrustCommand),
    /// Check the audit log.
    #[command(subcommand)]
    Audit(AuditCommand),
    /// Print the version and the protocol ranges.
    Version,
}

#[derive(Debug, Subcommand)]
enum KeyCommand {
    /// Replace the signing key and revoke the old one.
    Reset(trust::Reset),
}

#[derive(Debug, Subcommand)]
enum TrustCommand {
    /// Pin the active key as the one verifiers trust.
    Accept(trust::Accept),
}

#[derive(Debug, Subcommand)]
enum AuditCommand {
    /// Check the log's chain, its recorded head and, with a repository, its receipts.
    Verify(audit::Verify),
}

impl Command {
    /// The name `command` carries in JSON.
    const fn name(&self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Serve { .. } => "serve",
            Self::Stop => "stop",
            Self::Status => "status",
            Self::Pair { .. } => "pair",
            Self::Unpair(_) => "unpair",
            Self::Key(KeyCommand::Reset(_)) => "key reset",
            Self::Trust(TrustCommand::Accept(_)) => "trust accept",
            Self::Audit(AuditCommand::Verify(_)) => "audit verify",
            Self::Version => "version",
        }
    }
}

/// The words a first argument may be, for naming a command that did not parse.
const WORDS: [&str; 10] = [
    "start", "serve", "stop", "status", "pair", "unpair", "key", "trust", "audit", "version",
];

/// Parses `args` (including the program name), runs the command and returns
/// the process exit code.
pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let args: Vec<OsString> = args.into_iter().collect();
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(error) => return usage(&args, &error),
    };
    let name = cli.command.name();
    if let Command::Serve { detached } = cli.command {
        return match lifecycle::serve(detached) {
            Ok(()) => ExitCode::SUCCESS,
            Err(failure) => report::finish(name, cli.json, Err(failure)),
        };
    }
    report::finish(name, cli.json, dispatch(cli.command, cli.json))
}

fn dispatch(command: Command, json: bool) -> Result<Done, Failure> {
    match command {
        Command::Version => return Ok(lifecycle::version()),
        Command::Start => return lifecycle::start(),
        Command::Stop => return lifecycle::stop(),
        _ => {}
    }
    let home = Home::open()?;
    match command {
        Command::Status => status::run(&home),
        Command::Pair { manual } => pairing::pair(&home, manual, json),
        Command::Unpair(args) => pairing::unpair(&home, &args),
        Command::Key(KeyCommand::Reset(args)) => trust::reset(&home, &args),
        Command::Trust(TrustCommand::Accept(args)) => trust::accept(&home, &args),
        Command::Audit(AuditCommand::Verify(args)) => audit::run(&home, &args),
        // Answered above, before any state is read.
        Command::Version | Command::Start | Command::Stop | Command::Serve { .. } => {
            Ok(Done::quiet())
        }
    }
}

/// A parse that did not yield a command: help and version print and exit 0,
/// anything else is a usage error, as text or, when `--json` is among the
/// arguments, as one object.
fn usage(args: &[OsString], error: &clap::Error) -> ExitCode {
    let json = args
        .iter()
        .skip(1)
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == "--json");
    if json
        && !matches!(
            error.kind(),
            ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
        )
    {
        let command = args
            .iter()
            .skip(1)
            .filter_map(|arg| arg.to_str())
            .find(|word| !word.starts_with('-'))
            .filter(|word| WORDS.contains(word))
            .unwrap_or("gate");
        return report::finish(command, true, Err(usage_failure(error)));
    }
    // Printing can only fail on a closed stream; the exit code still stands.
    let _ = error.print();
    let _ = io::stdout().flush();
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(2))
}

/// The parser's complaint without its usage block, as a failure.
fn usage_failure(error: &clap::Error) -> Failure {
    let rendered = error.render().to_string();
    let complaint: Vec<&str> = rendered
        .lines()
        .take_while(|line| !line.starts_with("Usage:"))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let message = complaint.join(" ");
    let message = message
        .strip_prefix("error: ")
        .unwrap_or(&message)
        .to_owned();
    Failure::usage(message).hinted(Hint::help(format!(
        "run `{} --help` for the commands",
        invocation::prefix()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_args(words: &[&str]) -> ExitCode {
        run(words.iter().map(OsString::from))
    }

    #[test]
    fn a_bare_call_or_an_unknown_command_is_a_usage_error() {
        assert_eq!(run_args(&["hex gate"]), ExitCode::from(2));
        assert_eq!(run_args(&["hex gate", "nope"]), ExitCode::from(2));
        assert_eq!(
            run_args(&["hex gate", "serve", "--nope"]),
            ExitCode::from(2)
        );
    }
}
